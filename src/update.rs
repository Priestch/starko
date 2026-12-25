//! Compile root-slot dependencies into queue entries. No runtime graph.
use crate::ir::{Binding, Block, Program, Reads};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, PartialEq)]
pub enum Route {
    Derived,            // no setter
    Direct(Vec<usize>), // group IDs; empty for event-only state
    Flush(usize),       // mark this dirty slot, then queue the ordered pass
}

#[derive(Debug)]
pub struct Group {
    pub reads: Reads,
    pub writers: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct UpdatePlan {
    pub routes: Vec<Route>, // indexed by physical value slot
    pub groups: Vec<Group>,
    pub derive: Vec<usize>, // declaration order, before any group runs
}

impl UpdatePlan {
    pub fn build(bindings: &[Binding], root: &mut Block, static_numeric: bool) -> Self {
        let mut plan = Self::default();
        let mut inputs = Reads::new();
        for (i, binding) in bindings.iter().enumerate() {
            if let Some(reads) = &binding.derived_from {
                plan.derive.push(i);
                inputs.extend(reads);
                plan.routes.push(Route::Derived);
            } else {
                plan.routes.push(Route::Direct(vec![]));
            }
        }

        // Group only pure root writers. Use their exact post-inlining reads,
        // not ultimate state sources: a stored result can compare unchanged.
        // IDs follow first occurrence, not the ordering of the map keys.
        let mut by_reads = BTreeMap::new();
        for (n, writer) in root.writers.iter().enumerate() {
            let reads = &writer.reads;
            if reads.is_empty() {
                continue; // mount only
            }
            let id = if static_numeric {
                *by_reads.entry(reads).or_insert(plan.groups.len())
            } else {
                plan.groups.len()
            };
            if id == plan.groups.len() {
                plan.groups.push(Group {
                    reads: reads.clone(),
                    writers: vec![],
                });
            }
            plan.groups[id].writers.push(n);
        }

        if plan.derive.is_empty() {
            for (id, group) in plan.groups.iter().enumerate() {
                for slot in &group.reads {
                    if let Route::Direct(ids) = &mut plan.routes[slot.index] {
                        ids.push(id);
                    }
                }
            }
        } else {
            for group in &plan.groups {
                inputs.extend(&group.reads);
            }
            for slot in inputs {
                let route = &mut plan.routes[slot.index];
                if !matches!(route, Route::Derived) {
                    *route = Route::Flush(root.alloc(1));
                }
            }
        }
        plan
    }

    pub fn ordered(&self) -> bool {
        self.routes
            .iter()
            .any(|route| matches!(route, Route::Flush(_)))
    }
}

impl Program {
    pub fn explain_plan(&self) -> String {
        let plan = &self.updates;
        let mut out = String::new();
        let names = |reads: &Reads| {
            reads
                .iter()
                .map(|s| self.bindings[s.index].name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        writeln!(
            out,
            "root: {}",
            if plan.ordered() {
                "ordered update0"
            } else {
                "direct"
            }
        )
        .unwrap();
        for (i, route) in plan.routes.iter().enumerate() {
            let target = match route {
                Route::Derived => continue,
                Route::Direct(ids) if ids.is_empty() => "no render".into(),
                Route::Direct(ids) => ids
                    .iter()
                    .map(|id| format!("group{id}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                Route::Flush(slot) => format!("dirty scope[{slot}], update0"),
            };
            writeln!(out, "  set{i} ({}) -> {target}", self.bindings[i].name).unwrap();
        }
        for &i in &plan.derive {
            let b = &self.bindings[i];
            writeln!(
                out,
                "  derive {} <- [{}]",
                b.name,
                names(b.derived_from.as_ref().unwrap())
            )
            .unwrap();
        }
        for (id, group) in plan.groups.iter().enumerate() {
            let writers = group
                .writers
                .iter()
                .map(|n| format!("write0_{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(out, "  group{id} [{}] -> {writers}", names(&group.reads)).unwrap();
        }
        out
    }
}
