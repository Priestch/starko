//! 语义分析：把名字解析成 (定义所在块, 槽位)，把读取集合反转成更新路径。
use crate::Result;
use crate::parser::{self, Expr, Node, Template};
use crate::update::{Route, UpdatePlan};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_MASK_CAPTURES: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot {
    pub block: usize,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRef {
    Scope(usize),
    Local(usize),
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

#[derive(Debug)]
pub struct DerivedSlot {
    pub slot: usize,
    pub name: String,
    pub init: Value,
    pub reads: Reads,
}

#[derive(Debug, Default)]
pub struct Block {
    pub depth: usize,
    pub conditional: bool,
    pub keyed: bool,
    pub slots: usize,
    pub temps: usize,
    pub mount: Vec<Op>,
    pub writers: Vec<Writer>,
    pub captures: Reads,
    // Component input slots: evaluated on create, refreshed on row update.
    pub inputs: Vec<(usize, Value, Reads)>,
    // Component-local const derivations: evaluated on create, updated on input/local change.
    pub derived: Vec<DerivedSlot>,
    // For id > 0 blocks with has_local_flush: maps local let slot -> dirty boolean slot.
    pub local_dirty_flags: BTreeMap<usize, usize>,
    pub dirty_inits: Vec<usize>,
}

#[derive(Debug)]
pub enum Op {
    Create(NodeRef, &'static str, Option<String>),
    // Root setters are indexed by binding; local ones by block and slot.
    Press(NodeRef, Vec<(SetterId, Value)>),
    Insert(Option<NodeRef>, NodeRef), // None: 挂到外层区域的锚点前
    Region(Option<NodeRef>, usize, usize),
    SwitchRegion(Option<NodeRef>, usize, Vec<usize>),
    Write(usize),
    StaticText(NodeRef, Vec<Value>),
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
        key: Option<(String, Value)>,
        conditional: bool,
        dirty_slot: Option<usize>,
    },
    Switch {
        slot: usize,
        branches: Vec<(Option<Value>, usize)>,
        dirty_slot: Option<usize>,
    },
}

impl Block {
    pub(crate) fn alloc(&mut self, width: usize) -> usize {
        let first = self.slots;
        self.slots += width;
        first
    }
    pub(crate) fn temp(&mut self) -> usize {
        let id = self.temps;
        self.temps += 1;
        id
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

fn alloc_host(block: &mut Block, id: usize, parent: Option<NodeRef>) -> NodeRef {
    if id != 0 && parent.is_none() {
        NodeRef::Scope(block.alloc(1))
    } else {
        NodeRef::Local(block.temp())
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
    let no_events = BTreeMap::new();
    program.node(template.root, &env, &no_events, 0, None)?;
    program.updates = UpdatePlan::build(
        &program.bindings,
        &mut program.blocks[0],
        plan.static_numeric,
    );
    program.alloc_local_flush_flags();
    program.alloc_dirty_slots();
    Ok(program)
}

impl Program {
    pub fn is_local(&self, block: usize, slot: usize) -> bool {
        self.locals
            .iter()
            .any(|l| l.block == block && l.slot == slot)
    }

    pub fn switch_captures(&self, branches: &[(Option<Value>, usize)]) -> Reads {
        let mut caps = Reads::new();
        for (_, child) in branches {
            caps.extend(&self.blocks[*child].captures);
        }
        caps
    }

    pub fn local_dep(&self, id: usize, slot: Slot) -> bool {
        if slot.block != id {
            return false;
        }
        if self.is_local(id, slot.index) {
            return true;
        }
        self.blocks[id]
            .derived
            .iter()
            .find(|d| d.slot == slot.index)
            .is_some_and(|d| d.reads.iter().any(|&s| self.local_dep(id, s)))
    }

    pub fn has_local_flush(&self, id: usize) -> bool {
        id > 0
            && self.blocks[id]
                .derived
                .iter()
                .any(|d| d.reads.iter().any(|&s| self.local_dep(id, s)))
    }

    pub fn max_captures(&self, id: usize) -> usize {
        if self.blocks[id].keyed {
            MAX_MASK_CAPTURES - 1
        } else {
            MAX_MASK_CAPTURES
        }
    }

    pub fn block_fine(&self, id: usize) -> bool {
        self.blocks[id].captures.len() <= self.max_captures(id)
    }

    fn capture_shift(&self, id: usize) -> u32 {
        if self.blocks[id].keyed { 2 } else { 1 }
    }

    pub fn possible_bits(&self, id: usize) -> u32 {
        let shift = self.capture_shift(id);
        let local_bits = if self.blocks[id].conditional {
            0
        } else if self.blocks[id].keyed {
            3
        } else {
            1
        };
        let cap_bits = ((1u32 << self.blocks[id].captures.len()) - 1) << shift;
        local_bits | cap_bits
    }

    pub fn capture_bit(&self, child: usize, slot: Slot) -> Option<u32> {
        if !self.block_fine(child) {
            return None;
        }
        let k = self.blocks[child]
            .captures
            .iter()
            .position(|&s| s == slot)?;
        Some(1u32 << k)
    }

    pub fn slot_mask(&self, id: usize, slot: Slot) -> u32 {
        if slot.block != id {
            return self
                .capture_bit(id, slot)
                .map_or(0, |b| b << self.capture_shift(id));
        }
        if slot.index == 1 {
            return if self.blocks[id].conditional { 0 } else { 1 };
        }
        if slot.index == 2 {
            return if self.blocks[id].keyed { 2 } else { 0 };
        }
        if let Some((_, _, reads)) = self.blocks[id]
            .inputs
            .iter()
            .find(|(s, _, _)| *s == slot.index)
        {
            return self.reads_mask(id, reads);
        }
        if let Some(d) = self.blocks[id]
            .derived
            .iter()
            .find(|d| d.slot == slot.index)
        {
            return self.reads_mask(id, &d.reads);
        }
        0
    }

    pub fn reads_mask(&self, id: usize, reads: &Reads) -> u32 {
        reads.iter().fold(0, |acc, &s| acc | self.slot_mask(id, s))
    }

    fn alloc_local_flush_flags(&mut self) {
        for id in 1..self.blocks.len() {
            if !self.has_local_flush(id) {
                continue;
            }
            let mut needed = BTreeSet::new();
            for d in &self.blocks[id].derived {
                for &s in &d.reads {
                    if s.block == id && self.is_local(id, s.index) {
                        needed.insert(s.index);
                    }
                }
            }
            for w in &self.blocks[id].writers {
                for &s in &w.reads {
                    if s.block == id && self.is_local(id, s.index) {
                        needed.insert(s.index);
                    }
                }
            }
            for slot_idx in needed {
                let flag = self.blocks[id].alloc(1);
                self.blocks[id].local_dirty_flags.insert(slot_idx, flag);
            }
        }
    }

    fn alloc_dirty_slots(&mut self) {
        let ordered = self.updates.ordered();
        for id in 0..self.blocks.len() {
            if id == 0 && ordered {
                continue;
            }
            for w_idx in 0..self.blocks[id].writers.len() {
                let needs_slot = match &self.blocks[id].writers[w_idx].target {
                    Target::Region { child, .. } => {
                        let caps = &self.blocks[*child].captures;
                        if caps.is_empty() || caps.len() > self.max_captures(*child) {
                            false
                        } else if id == 0 {
                            caps.len() > 1 || self.blocks[0].writers[w_idx].reads != *caps
                        } else {
                            caps.iter().any(|&s| self.local_dep(id, s))
                        }
                    }
                    Target::Switch { branches, .. } => {
                        let caps = self.switch_captures(branches);
                        if caps.is_empty() || caps.len() > MAX_MASK_CAPTURES {
                            false
                        } else if id == 0 {
                            true
                        } else {
                            caps.iter().any(|&s| self.local_dep(id, s))
                        }
                    }
                    Target::Text(..) => false,
                };
                if needs_slot {
                    let ds = self.blocks[id].alloc(1);
                    self.blocks[id].dirty_inits.push(ds);
                    match &mut self.blocks[id].writers[w_idx].target {
                        Target::Region { dirty_slot, .. } | Target::Switch { dirty_slot, .. } => {
                            *dirty_slot = Some(ds);
                        }
                        Target::Text(..) => {}
                    }
                }
            }
        }
    }

    fn bind_actions(
        &self,
        actions: Vec<parser::Action>,
        env: &Env,
        events: &BTreeMap<String, Vec<(SetterId, Value)>>,
    ) -> Result<Vec<(SetterId, Value)>> {
        let mut updates = Vec::new();
        for action in actions {
            match action {
                parser::Action::Assign(action) => {
                    let slot = match lookup(env, &action.target)? {
                        Access::Slot {
                            slot,
                            writable: true,
                        } => slot,
                        Access::Slot { slot, .. } if slot.block != 0 && slot.index <= 2 => {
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
                parser::Action::Call(name) => {
                    let bound = events
                        .get(&name)
                        .ok_or_else(|| format!("missing event callback input.{name}"))?;
                    updates.extend(bound.iter().cloned());
                }
            }
        }
        Ok(updates)
    }

    fn node(
        &mut self,
        node: Node,
        env: &Env,
        events: &BTreeMap<String, Vec<(SetterId, Value)>>,
        id: usize,
        parent: Option<NodeRef>,
    ) -> Result<()> {
        match node {
            Node::View(class, children) => {
                let host = alloc_host(&mut self.blocks[id], id, parent);
                self.blocks[id].mount.push(Op::Create(host, "view", class));
                for child in children {
                    self.node(child, env, events, id, Some(host))?;
                }
                self.blocks[id].mount.push(Op::Insert(parent, host));
            }
            Node::Text(class, parts) => {
                let mut reads = Reads::new();
                let parts = parts
                    .into_iter()
                    .map(|e| bind(e, env, &mut reads))
                    .collect::<Result<_>>()?;
                if reads.is_empty() {
                    let host = alloc_host(&mut self.blocks[id], id, parent);
                    let block = &mut self.blocks[id];
                    block.mount.push(Op::Create(host, "text", class));
                    block.mount.push(Op::StaticText(host, parts));
                    block.mount.push(Op::Insert(parent, host));
                } else {
                    let block = &mut self.blocks[id];
                    let slot = block.alloc(3); // Text 宿主、raw text、上一次的字符串
                    let host = NodeRef::Scope(slot);
                    block.mount.push(Op::Create(host, "text", class));
                    block.writer(id, reads, Target::Text(slot, parts));
                    block.mount.push(Op::Insert(parent, host));
                }
            }
            Node::Button(class, title, actions) => {
                let updates = self.bind_actions(actions, env, events)?;
                let host = alloc_host(&mut self.blocks[id], id, parent);
                // The button look is a host concern: overridable per call, one default.
                let class = class.unwrap_or_else(|| "rounded-lg bg-primary px-5 py-3".into());
                self.blocks[id]
                    .mount
                    .push(Op::Create(host, "view", Some(class)));
                self.blocks[id].mount.push(Op::Press(host, updates));
                self.node(
                    Node::Text(Some("text-primary-foreground".into()), title),
                    env,
                    events,
                    id,
                    Some(host),
                )?;
                self.blocks[id].mount.push(Op::Insert(parent, host));
            }
            Node::If(test, children) => {
                self.region(id, parent, env, events, vec![], test, None, children)?
            }
            Node::Switch(branches) => self.switch(id, parent, env, events, branches)?,
            Node::For {
                params,
                source,
                by,
                body,
            } => self.region(id, parent, env, events, params, source, by, body)?,
            Node::Component {
                decls,
                inputs,
                events: comp_events,
                body,
            } => {
                let mut child_events = BTreeMap::new();
                for (name, actions) in comp_events {
                    child_events.insert(name, self.bind_actions(actions, env, events)?);
                }
                // A dynamic instance keeps its state in the enclosing row scope:
                // allocated with the row, cleared by its drop, re-initialized on
                // remount. The env is private: outer names never resolve here.
                let mut inner: Env = BTreeMap::new();
                for (name, caller) in inputs {
                    // Input props bind in the CALLER's environment, before the
                    // private one takes over; their reads become row captures.
                    let mut reads = Reads::new();
                    let value = bind(caller, env, &mut reads)?;
                    let slot = Slot {
                        block: id,
                        index: self.blocks[id].alloc(1),
                    };
                    let block = &mut self.blocks[id];
                    block.mount.push(Op::Define(slot.index, value.clone()));
                    block
                        .captures
                        .extend(reads.iter().copied().filter(|s| s.block != id));
                    block.inputs.push((slot.index, value, reads));
                    inner.insert(
                        name,
                        Access::Slot {
                            slot,
                            writable: false,
                        },
                    );
                }
                for decl in decls {
                    if decl.derived {
                        let mut reads = Reads::new();
                        let init = bind(decl.init, &inner, &mut reads)?;
                        let slot = Slot {
                            block: id,
                            index: self.blocks[id].alloc(1),
                        };
                        let block = &mut self.blocks[id];
                        block.mount.push(Op::Define(slot.index, init.clone()));
                        block
                            .captures
                            .extend(reads.iter().copied().filter(|s| s.block != id));
                        block.derived.push(DerivedSlot {
                            slot: slot.index,
                            name: decl.name.clone(),
                            init,
                            reads,
                        });
                        inner.insert(
                            decl.name,
                            Access::Slot {
                                slot,
                                writable: false,
                            },
                        );
                    } else {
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
                }
                self.node(*body, &inner, &child_events, id, parent)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn region(
        &mut self,
        id: usize,
        parent: Option<NodeRef>,
        env: &Env,
        events: &BTreeMap<String, Vec<(SetterId, Value)>>,
        params: Vec<String>,
        source: Expr,
        by: Option<(String, Expr)>,
        children: Vec<Node>,
    ) -> Result<()> {
        let child = self.blocks.len();
        let conditional = params.is_empty();
        let keyed = by.is_some();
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
            conditional,
            keyed,
            slots: 3,
            ..Block::default()
        });
        for node in children {
            self.node(node, &local, events, child, None)?;
        }
        let mut reads = self.blocks[child].captures.clone();
        let source = bind(source, env, &mut reads)?;
        let key = by
            .map(|(param, expr)| Ok::<_, String>((param, bind(expr, env, &mut reads)?)))
            .transpose()?;
        let block = &mut self.blocks[id];
        let slot = block.alloc(if keyed { 4 } else { 3 });
        block.mount.push(Op::Region(parent, slot, child));
        block.writer(
            id,
            reads,
            Target::Region {
                slot,
                child,
                source,
                key,
                conditional,
                dirty_slot: None,
            },
        );
        Ok(())
    }

    fn switch(
        &mut self,
        id: usize,
        parent: Option<NodeRef>,
        env: &Env,
        events: &BTreeMap<String, Vec<(SetterId, Value)>>,
        branches: Vec<(Option<Expr>, Vec<Node>)>,
    ) -> Result<()> {
        let mut reads = Reads::new();
        let mut lowered = Vec::with_capacity(branches.len());
        let mut child_ids = Vec::with_capacity(branches.len());
        for (test, children) in branches {
            let test = test.map(|t| bind(t, env, &mut reads)).transpose()?;
            let child = self.blocks.len();
            self.blocks.push(Block {
                depth: self.blocks[id].depth + 1,
                conditional: true,
                slots: 3,
                ..Block::default()
            });
            for node in children {
                self.node(node, env, events, child, None)?;
            }
            reads.extend(self.blocks[child].captures.iter().copied());
            lowered.push((test, child));
            child_ids.push(child);
        }
        let block = &mut self.blocks[id];
        let slot = block.alloc(3);
        block.mount.push(Op::SwitchRegion(parent, slot, child_ids));
        block.writer(
            id,
            reads,
            Target::Switch {
                slot,
                branches: lowered,
                dirty_slot: None,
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
                "\nblock {id}{}: {} slots, {} temps, captures {:?}, dirty_inits {:?}",
                if block.keyed { " (keyed)" } else { "" },
                block.slots,
                block.temps,
                block.captures,
                block.dirty_inits
            );
            if id > 0 {
                if self.block_fine(id) {
                    println!("  possible_bits: {:#b}", self.possible_bits(id));
                } else {
                    println!("  update: coarse (> {} captures)", MAX_MASK_CAPTURES);
                }
            }
            for (slot, value, reads) in &block.inputs {
                let mask = if id > 0 && self.block_fine(id) {
                    format!(" (mask {:#b})", self.reads_mask(id, reads))
                } else {
                    String::new()
                };
                println!("  input scope[{slot}] = {value:?}{mask}");
            }
            for d in &block.derived {
                let mask = if id > 0 && self.block_fine(id) {
                    format!(" (mask {:#b})", self.reads_mask(id, &d.reads))
                } else {
                    String::new()
                };
                println!(
                    "  derived {} scope[{}] = {:?} <- {:?}{mask}",
                    d.name, d.slot, d.init, d.reads
                );
            }
            if !block.local_dirty_flags.is_empty() {
                println!("  local_dirty_flags: {:?}", block.local_dirty_flags);
            }
            for op in &block.mount {
                if let Op::Write(i) = op {
                    let w = &block.writers[*i];
                    let mask = if id > 0 && self.block_fine(id) {
                        let m = self.reads_mask(id, &w.reads);
                        if m == 0 {
                            " [update: none]".into()
                        } else {
                            format!(" [mask {m:#b}]")
                        }
                    } else {
                        String::new()
                    };
                    println!("  write{id}_{i}: {:?} <- {:?}{mask}", w.target, w.reads);
                } else {
                    println!("  {op:?}");
                }
            }
        }
    }
}
