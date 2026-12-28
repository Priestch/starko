//! Declaration identities shared by lowering and the static-section analysis.
//! Only a pure static section can discard or move computations.
use crate::Result;
use crate::parser::{Action, Declaration, Expr, Node, Template};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BindingId(pub usize);

type Env = BTreeMap<String, BindingId>;
type Sources = BTreeSet<BindingId>;

#[derive(Debug, PartialEq)]
pub(crate) enum Kind {
    State,
    Alias(BindingId), // The immediate declaration, not necessarily the storage owner.
    Derived,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Storage {
    Eliminated,
    Shared,
    Inline,
    Stored,
}

#[derive(Debug)]
pub(crate) struct Binding {
    pub name: String,
    pub kind: Kind,
    pub init: Value,
    pub canonical: BindingId,
    sources: Sources,
    pub storage: Storage,
}

#[derive(Debug)]
pub(crate) struct Value {
    pub expr: Expr<BindingId>,
    // Keep occurrences: b+b has two reads, although it has just one source.
    reads: Vec<BindingId>,
}

#[derive(Debug)]
struct Event {
    target: BindingId,
    value: Value,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub(crate) bindings: Vec<Binding>,
    pub(crate) static_numeric: bool,
    texts: Vec<Vec<Value>>,
    handlers: Vec<Vec<Event>>,
}

fn lookup(env: &Env, name: &str) -> Result<BindingId> {
    env.get(name)
        .copied()
        .ok_or_else(|| format!("unknown binding `{name}`"))
}

fn resolve(expr: Expr, env: &Env) -> Result<Value> {
    let mut reads = vec![];
    let expr = expr.try_substitute(&mut |name| {
        let id = lookup(env, &name)?;
        reads.push(id);
        Ok(Expr::Read(id))
    })?;
    Ok(Value { expr, reads })
}

// Only unsupported syntax disables the optimization. Invalid names and writes
// must still be diagnosed, even inside an otherwise dead initializer.
fn numeric<V>(expr: &Expr<V>) -> bool {
    match expr {
        Expr::Read(_) | Expr::Number(_) => true,
        Expr::Increment(x) => numeric(x),
        Expr::Binary("+" | "-" | "*", l, r) => numeric(l) && numeric(r),
        _ => false,
    }
}

fn check_section(node: &Node) -> Result<()> {
    let part = |e: &Expr| matches!(e, Expr::String(_)) || numeric(e);
    match node {
        Node::View(_, children) => children.iter().try_for_each(check_section),
        Node::Text(_, parts) if parts.iter().all(part) => Ok(()),
        Node::Button(_, title, actions)
            if title.iter().all(part)
                && actions
                    .iter()
                    .all(|a| matches!(a, Action::Assign(a) if numeric(&a.value))) =>
        {
            Ok(())
        }
        Node::If(..) | Node::Switch(..) | Node::For { .. } | Node::Component { .. } => {
            Err("--semantic requires a static section; if/for are not supported".into())
        }
        _ => Err(NUMERIC_ERROR.into()),
    }
}

const NUMERIC_ERROR: &str = "--semantic supports only numeric reads, integers and + - *";

fn declarations(decls: Vec<Declaration>) -> Result<(Vec<Binding>, Env)> {
    let mut bindings: Vec<Binding> = vec![];
    let mut env = Env::new();
    // A declaration can only read earlier declarations, so sources are ready
    // in one forward pass. A let initializer is a snapshot, not a subscription.
    for decl in decls {
        let name = decl.name;
        if env.contains_key(&name) {
            return Err(format!("duplicate state `{name}`"));
        }
        let init = resolve(decl.init, &env)?;
        let id = BindingId(bindings.len());
        let (kind, canonical, sources) = if !decl.derived {
            (Kind::State, id, Sources::from([id]))
        } else if let Expr::Read(target) = init.expr {
            let owner = &bindings[target.0];
            (Kind::Alias(target), owner.canonical, owner.sources.clone())
        } else {
            (Kind::Derived, id, sources(&bindings, &init.reads))
        };
        env.insert(name.clone(), id);
        bindings.push(Binding {
            name,
            kind,
            init,
            canonical,
            sources,
            storage: if canonical == id {
                Storage::Stored
            } else {
                Storage::Shared
            },
        });
    }
    Ok((bindings, env))
}

fn sources(bindings: &[Binding], reads: &[BindingId]) -> Sources {
    reads
        .iter()
        .flat_map(|id| bindings[id.0].sources.iter().copied())
        .collect()
}

pub fn analyze(template: Template) -> Result<Plan> {
    plan(template.declarations, &template.root, true).map(|(plan, _)| plan)
}

pub(crate) fn for_lowering(decls: Vec<Declaration>, root: &Node) -> Result<(Plan, Env)> {
    plan(decls, root, false)
}

fn plan(decls: Vec<Declaration>, root: &Node, strict: bool) -> Result<(Plan, Env)> {
    let (bindings, env) = declarations(decls)?;
    let mut plan = Plan {
        bindings,
        ..Plan::default()
    };
    let eligible = if plan.bindings.iter().all(|b| numeric(&b.init.expr)) {
        check_section(root)
    } else {
        Err(NUMERIC_ERROR.into())
    };
    match eligible {
        Ok(()) => {
            plan.collect(root, &env)?;
            plan.plan_storage();
            plan.static_numeric = true;
        }
        Err(e) if strict => return Err(e),
        // Keep the original layout for arrays and regions, including loop shadowing.
        Err(_) => {}
    }
    Ok((plan, env))
}

impl Plan {
    fn sources(&self, reads: &[BindingId]) -> Sources {
        sources(&self.bindings, reads)
    }

    fn collect(&mut self, node: &Node, env: &Env) -> Result<()> {
        match node {
            Node::View(_, children) => {
                for child in children {
                    self.collect(child, env)?;
                }
            }
            Node::Text(_, parts) => {
                let mut values = vec![];
                for part in parts {
                    if !matches!(part, Expr::String(_)) {
                        values.push(resolve(part.clone(), env)?);
                    }
                }
                self.texts.push(values);
            }
            Node::Button(_, title, actions) => {
                let values = title
                    .iter()
                    .filter(|v| !matches!(v, Expr::String(_)))
                    .map(|v| resolve(v.clone(), env))
                    .collect::<Result<Vec<_>>>()?;
                if !values.is_empty() {
                    self.texts.push(values);
                }
                let mut events = vec![];
                for action in actions {
                    let Action::Assign(action) = action else {
                        return Err(
                            "--semantic requires a static section; if/for are not supported".into(),
                        );
                    };
                    let target = lookup(env, &action.target)?;
                    // Check the authored declaration before following any aliases.
                    if self.bindings[target.0].kind != Kind::State {
                        return Err(format!("read-only const `{}`", action.target));
                    }
                    events.push(Event {
                        target,
                        value: resolve(action.value.clone(), env)?,
                    });
                }
                self.handlers.push(events);
            }
            Node::If(..) | Node::Switch(..) | Node::For { .. } | Node::Component { .. } => {
                return Err(
                    "--semantic requires a static section; if/for are not supported".into(),
                );
            }
        }
        Ok(())
    }

    fn plan_storage(&mut self) {
        #[derive(Default)]
        struct Uses {
            eager: usize,
            retained: bool,
        }
        let mut uses: Vec<_> = self.bindings.iter().map(|_| Uses::default()).collect();
        for value in self.texts.iter().flatten() {
            for id in &value.reads {
                uses[id.0].eager += 1;
            }
        }
        // A handler needs the current state or the last rendered derived value.
        // Substituting a derived expression here would change what the event sees.
        for event in self.handlers.iter().flatten() {
            uses[event.target.0].retained = true;
            for id in &event.value.reads {
                uses[id.0].retained = true;
            }
        }
        // Work backwards from live consumers. Dead initializers never keep their
        // inputs alive. An alias forwards the *kind and count* of its uses.
        for (i, binding) in self.bindings.iter_mut().enumerate().rev() {
            let Uses { eager, retained } = uses[i];
            if eager == 0 && !retained {
                binding.storage = Storage::Eliminated;
                continue;
            }
            if let Kind::Alias(target) = binding.kind {
                binding.storage = Storage::Shared;
                uses[target.0].eager += eager;
                uses[target.0].retained |= retained;
                continue;
            }
            binding.storage = if binding.kind == Kind::Derived && eager == 1 && !retained {
                Storage::Inline
            } else {
                Storage::Stored
            };
            for id in &binding.init.reads {
                uses[id.0].eager += 1;
            }
        }
    }
}

impl Display for BindingId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

fn ids<'a>(items: impl IntoIterator<Item = &'a BindingId>) -> String {
    let names = items
        .into_iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    format!("[{}]", names.join(", "))
}

impl Display for Plan {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (i, b) in self.bindings.iter().enumerate() {
            write!(f, "Binding #{i} {}: ", b.name)?;
            match b.kind {
                Kind::State => write!(f, "State")?,
                Kind::Alias(target) => write!(f, "Alias({target})")?,
                Kind::Derived => write!(f, "Derived")?,
            }
            writeln!(
                f,
                " canonical={} reads={} sources={} storage={:?}",
                b.canonical,
                ids(&b.init.reads),
                ids(&b.sources),
                b.storage
            )?;
        }
        for (i, text) in self.texts.iter().enumerate() {
            let reads: Vec<_> = text
                .iter()
                .flat_map(|part| part.reads.iter().copied())
                .collect();
            writeln!(
                f,
                "Text #{i}: reads={} sources={}",
                ids(&reads),
                ids(&self.sources(&reads))
            )?;
        }
        for (i, handler) in self.handlers.iter().enumerate() {
            for event in handler {
                let reads = &event.value.reads;
                let owners = reads.iter().map(|id| &self.bindings[id.0].canonical);
                writeln!(
                    f,
                    "Event #{i}: write={} reads={} read_from={}",
                    event.target,
                    ids(reads),
                    ids(owners)
                )?;
            }
        }
        Ok(())
    }
}
