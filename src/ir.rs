//! 语义分析：把名字解析成 (定义所在块, 槽位)，把读取集合反转成更新路径。
use crate::Result;
use crate::parser::{Expr, Node, Template};
use crate::update::{Route, UpdatePlan};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot {
    pub block: usize,
    pub index: usize,
}

// Read ownership and write permission are independent: a const alias of
// a writable let reads its slot, but cannot be used as an assignment target.
#[derive(Clone)]
enum Access {
    Slot { slot: Slot, writable: bool },
    Inline { value: Value, reads: Reads },
}

impl Access {
    // Slots may be read repeatedly. An inline tree has exactly one live use:
    // move it through the chain instead of cloning every growing prefix.
    fn input(entry: &mut Option<Self>) -> Result<Self> {
        match entry {
            Some(Self::Slot { slot, .. }) => Ok(Self::Slot {
                slot: *slot,
                writable: false,
            }),
            _ => entry
                .take()
                .ok_or_else(|| "missing live input in storage plan".into()),
        }
    }

    fn read(self, reads: &mut Reads) -> Value {
        match self {
            Self::Slot { slot, .. } => {
                reads.insert(slot);
                Expr::Read(slot)
            }
            Self::Inline {
                value,
                reads: inputs,
            } => {
                // The consumer now depends on the expression's physical inputs.
                reads.extend(inputs);
                value
            }
        }
    }
}

type Env = BTreeMap<String, Access>;
pub(crate) type Reads = BTreeSet<Slot>;
pub type Value = Expr<Slot>;

#[derive(Debug)]
pub struct Program {
    pub bindings: Vec<Binding>,
    pub locals: Vec<Local>,
    pub blocks: Vec<Block>,
    pub updates: UpdatePlan,
    static_numeric: bool,
}

#[derive(Debug)]
pub struct Binding {
    pub name: String,
    pub init: Value,
    // None: mutable, initialized once. Some(empty): a read-only literal.
    pub derived_from: Option<Reads>,
}

#[derive(Debug, Default)]
pub struct Block {
    pub depth: usize,
    pub slots: usize,
    pub mount: Vec<Op>,
    pub writers: Vec<Writer>,
    pub captures: Reads,
    // Component input slots: evaluated on create, refreshed on row update.
    pub inputs: Vec<(usize, Value)>,
}

#[derive(Debug)]
pub enum Op {
    Create(usize, &'static str, Option<String>),
    // Root setters are indexed by binding; local ones by block and slot.
    Press(usize, Vec<(SetterId, Value)>),
    Insert(Option<usize>, usize), // None: 挂到外层区域的锚点前
    Region(Option<usize>, usize, usize),
    Write(usize),
    // Component-local state, initialized in the row's create function.
    Define(usize, Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetterId {
    Root(usize),
    Local { block: usize, slot: usize },
}

#[derive(Debug)]
pub struct Local {
    pub block: usize,
    pub slot: usize,
    pub name: String,
}

#[derive(Debug)]
pub struct Writer {
    pub reads: Reads,
    pub target: Target,
}

#[derive(Debug)]
pub enum Target {
    Text(usize, Vec<Value>),
    Region {
        slot: usize,
        child: usize,
        source: Value,
        conditional: bool,
    },
}

impl Block {
    pub(crate) fn alloc(&mut self, width: usize) -> usize {
        let first = self.slots;
        self.slots += width;
        first
    }
    fn writer(&mut self, id: usize, reads: Reads, target: Target) {
        self.captures.extend(reads.iter().filter(|s| s.block != id));
        self.mount.push(Op::Write(self.writers.len()));
        self.writers.push(Writer { reads, target });
    }

    pub fn affected(&self, slot: Slot) -> impl Iterator<Item = usize> + '_ {
        self.writers
            .iter()
            .enumerate()
            .filter_map(move |(i, w)| w.reads.contains(&slot).then_some(i))
    }
}

fn lookup<'a>(env: &'a Env, name: &str) -> Result<&'a Access> {
    env.get(name)
        .ok_or_else(|| format!("unknown binding `{name}`"))
}

fn bind(expr: Expr, env: &Env, reads: &mut Reads) -> Result<Value> {
    expr.try_substitute(&mut |name| Ok(lookup(env, &name)?.clone().read(reads)))
}

pub fn lower(template: Template) -> Result<Program> {
    use crate::semantic::{self, Kind, Storage};
    let (plan, names) = semantic::for_lowering(template.declarations, &template.root)?;
    let declarations = plan.bindings;
    let mut root = Block::default();
    let mut bindings = vec![];
    // Indexed by BindingId. Only Stored declarations get dense physical slots.
    let mut layout: Vec<Option<Access>> = Vec::with_capacity(declarations.len());
    for decl in declarations {
        if decl.storage == Storage::Eliminated {
            layout.push(None);
            continue;
        }
        if let Kind::Alias(target) = decl.kind {
            // Each hop passes on the canonical slot or the single-use tree.
            let access = Access::input(&mut layout[target.0])?;
            layout.push(Some(access));
            continue;
        }
        let mut reads = Reads::new();
        let init = decl
            .init
            .expr
            .try_substitute(&mut |id| Ok(Access::input(&mut layout[id.0])?.read(&mut reads)))?;
        if decl.storage == Storage::Inline {
            layout.push(Some(Access::Inline { value: init, reads }));
        } else {
            let writable = decl.kind == Kind::State;
            bindings.push(Binding {
                name: decl.name,
                init,
                derived_from: (!writable).then_some(reads),
            });
            let slot = Slot {
                block: 0,
                index: root.alloc(1),
            };
            layout.push(Some(Access::Slot { slot, writable }));
        }
    }
    let env = names
        .into_iter()
        .filter_map(|(name, id)| layout[id.0].take().map(|a| (name, a)))
        .collect();
    let mut program = Program {
        bindings,
        locals: Vec::new(),
        blocks: vec![root],
        updates: UpdatePlan::default(),
        static_numeric: plan.static_numeric,
    };
    program.node(template.root, &env, 0, None)?;
    program.updates = UpdatePlan::build(
        &program.bindings,
        &mut program.blocks[0],
        plan.static_numeric,
    );
    Ok(program)
}

impl Program {
    fn node(&mut self, node: Node, env: &Env, id: usize, parent: Option<usize>) -> Result<()> {
        let block = &mut self.blocks[id];
        match node {
            Node::View(class, children) => {
                let host = block.alloc(1);
                block.mount.push(Op::Create(host, "view", class));
                for child in children {
                    self.node(child, env, id, Some(host))?;
                }
                self.blocks[id].mount.push(Op::Insert(parent, host));
            }
            Node::Text(class, parts) => {
                let host = block.alloc(3); // Text 宿主、raw text、上一次的字符串
                block.mount.push(Op::Create(host, "text", class));
                let mut reads = Reads::new();
                let parts = parts
                    .into_iter()
                    .map(|e| bind(e, env, &mut reads))
                    .collect::<Result<_>>()?;
                block.writer(id, reads, Target::Text(host, parts));
                block.mount.push(Op::Insert(parent, host));
            }
            Node::Button(class, title, actions) => {
                let host = block.alloc(1);
                // The button look is a host concern: overridable per call, one default.
                let class = class.unwrap_or_else(|| "rounded-lg bg-primary px-5 py-3".into());
                block.mount.push(Op::Create(host, "view", Some(class)));
                let mut updates = vec![];
                for action in actions {
                    let slot = match lookup(env, &action.target)? {
                        Access::Slot {
                            slot,
                            writable: true,
                        } => slot,
                        Access::Slot { slot, .. } if slot.block != 0 => {
                            return Err(format!("read-only loop parameter `{}`", action.target));
                        }
                        _ => return Err(format!("read-only const `{}`", action.target)),
                    };
                    // 事件读取不属于渲染依赖；点击时才读取当时的值。
                    let value = bind(action.value, env, &mut Reads::new())?;
                    // Only the numeric subset proves that ++ needs no coercion.
                    let value = match value {
                        Expr::Increment(x) if self.static_numeric => {
                            Expr::Binary("+", x, Box::new(Expr::Number(1)))
                        }
                        other => other,
                    };
                    // Root binding i lives at root slot i; a component-local
                    // state slot addresses its own block's setter.
                    let setter = if slot.block == 0 {
                        SetterId::Root(slot.index)
                    } else {
                        SetterId::Local {
                            block: slot.block,
                            slot: slot.index,
                        }
                    };
                    updates.push((setter, value));
                }
                block.mount.push(Op::Press(host, updates));
                self.node(
                    Node::Text(Some("text-primary-foreground".into()), title),
                    env,
                    id,
                    Some(host),
                )?;
                self.blocks[id].mount.push(Op::Insert(parent, host));
            }
            Node::If(test, children) => self.region(id, parent, env, vec![], test, children)?,
            Node::For(params, source, children) => {
                self.region(id, parent, env, params, source, children)?
            }
            Node::Component { decls, input, body } => {
                // A dynamic instance keeps its state in the enclosing row scope:
                // allocated with the row, cleared by its drop, re-initialized on
                // remount. The env is private: outer names never resolve here.
                let mut inner: Env = BTreeMap::new();
                if let Some((name, caller)) = input {
                    // An input prop binds in the CALLER's environment, before the
                    // private one takes over; its reads become row captures.
                    let mut reads = Reads::new();
                    let value = bind(caller.clone(), env, &mut reads)?;
                    let slot = Slot {
                        block: id,
                        index: self.blocks[id].alloc(1),
                    };
                    let block = &mut self.blocks[id];
                    block.mount.push(Op::Define(slot.index, value.clone()));
                    block.inputs.push((slot.index, value));
                    block
                        .captures
                        .extend(reads.into_iter().filter(|s| s.block != id));
                    inner.insert(
                        name,
                        Access::Slot {
                            slot,
                            writable: false,
                        },
                    );
                }
                for decl in decls {
                    let init = bind(decl.init, &inner, &mut Reads::new())?;
                    let slot = Slot {
                        block: id,
                        index: self.blocks[id].alloc(1),
                    };
                    self.blocks[id].mount.push(Op::Define(slot.index, init));
                    self.locals.push(Local {
                        block: id,
                        slot: slot.index,
                        name: decl.name.clone(),
                    });
                    inner.insert(
                        decl.name,
                        Access::Slot {
                            slot,
                            writable: true,
                        },
                    );
                }
                self.node(*body, &inner, id, parent)?;
            }
        }
        Ok(())
    }

    fn region(
        &mut self,
        id: usize,
        parent: Option<usize>,
        env: &Env,
        params: Vec<String>,
        source: Expr,
        children: Vec<Node>,
    ) -> Result<()> {
        let child = self.blocks.len();
        let conditional = params.is_empty();
        let mut local = env.clone();
        for (i, name) in params.into_iter().enumerate() {
            let prev = local.insert(
                name.clone(),
                Access::Slot {
                    slot: Slot {
                        block: child,
                        index: i + 1,
                    },
                    writable: false,
                },
            );
            if matches!(prev, Some(Access::Slot { slot, .. }) if slot.block == child) {
                return Err(format!("duplicate parameter `{name}`"));
            }
        }
        // 子块前三项是运行时提供的 [outer, item, index]，不复制外部状态。
        self.blocks.push(Block {
            depth: self.blocks[id].depth + 1,
            slots: 3,
            ..Block::default()
        });
        for node in children {
            self.node(node, &local, child, None)?;
        }
        let mut reads = self.blocks[child].captures.clone();
        let source = bind(source, env, &mut reads)?;
        let block = &mut self.blocks[id];
        let slot = block.alloc(3);
        block.mount.push(Op::Region(parent, slot, child));
        block.writer(
            id,
            reads,
            Target::Region {
                slot,
                child,
                source,
                conditional,
            },
        );
        Ok(())
    }

    pub fn explain(&self) {
        for local in &self.locals {
            println!(
                "local set{}_{} ({}) in block {}",
                local.block, local.slot, local.name, local.block
            );
        }
        for (index, binding) in self.bindings.iter().enumerate() {
            let slot = Slot { block: 0, index };
            let derived = self
                .bindings
                .iter()
                .filter(|b| {
                    b.derived_from
                        .as_ref()
                        .is_some_and(|reads| reads.contains(&slot))
                })
                .map(|b| b.name.clone());
            let writers = self.blocks[0].affected(slot).map(|n| format!("write0_{n}"));
            let targets: Vec<_> = derived.chain(writers).collect();
            println!(
                "{} = scope[{index}] -> {}",
                binding.name,
                targets.join(", ")
            );
            if let Route::Flush(dirty) = self.updates.routes[index] {
                println!("  dirty: scope[{dirty}]");
            }
            if binding.derived_from.is_some() {
                println!("  derive: {:?}", binding.init);
            }
        }
        for (id, block) in self.blocks.iter().enumerate() {
            println!(
                "\nblock {id}: {} slots, captures {:?}",
                block.slots, block.captures
            );
            for (slot, value) in &block.inputs {
                println!("  input scope[{slot}] = {value:?}");
            }
            for op in &block.mount {
                if let Op::Write(i) = op {
                    let w = &block.writers[*i];
                    println!("  write{id}_{i}: {:?} <- {:?}", w.target, w.reads);
                } else {
                    println!("  {op:?}");
                }
            }
        }
    }
}
