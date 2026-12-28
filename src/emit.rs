//! 后端只接收已绑定的 IR，不再查询变量名或重新分析源码。
use crate::ir::{MAX_MASK_CAPTURES, NodeRef, Op, Program, Reads, SetterId, Slot, Target, Value};
use crate::parser::Expr;
use crate::update::Route;
use std::fmt::Write;

fn condition(reads: &Reads) -> String {
    reads
        .iter()
        .map(|slot| format!("changed{}", slot.index))
        .collect::<Vec<_>>()
        .join(" || ")
}

fn outer(distance: usize) -> String {
    format!("scope{}", "[0]".repeat(distance))
}

fn node_ref(r: NodeRef) -> String {
    match r {
        NodeRef::Scope(s) => format!("scope[{s}]"),
        NodeRef::Local(t) => format!("v{t}"),
    }
}

fn key_js(key: &str) -> String {
    let bare = !key.is_empty()
        && !key.starts_with(|c: char| c.is_ascii_digit())
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'));
    if bare {
        key.into()
    } else {
        serde_json::to_string(key).unwrap()
    }
}

impl Program {
    fn js(&self, e: &Value, depth: usize) -> String {
        let sub = |v| self.js(v, depth);
        match e {
            Expr::Read(s) => format!("{}[{}]", outer(depth - self.blocks[s.block].depth), s.index),
            Expr::String(s) => serde_json::to_string(s).unwrap(),
            Expr::Number(n) => n.to_string(),
            Expr::Bool(b) => b.to_string(),
            Expr::Array(items) => {
                format!("[{}]", items.iter().map(sub).collect::<Vec<_>>().join(", "))
            }
            Expr::Spread(x) => format!("...{}", sub(x)),
            Expr::Not(x) => format!("(!{})", sub(x)),
            Expr::Increment(x) => format!("(+{} + 1)", sub(x)),
            Expr::Binary(op, l, r) => format!("({} {op} {})", sub(l), sub(r)),
            Expr::Length(x) => format!("({}).length", sub(x)),
            Expr::Slice(x, a, b) => format!("({}).slice({}, {})", sub(x), sub(a), sub(b)),
            Expr::Member(x, name) => format!("({}).{}", sub(x), name),
            Expr::Index(x, i) => format!("({})[{}]", sub(x), sub(i)),
            Expr::Object(fields) => {
                let items = fields
                    .iter()
                    .map(|(k, v)| match k {
                        Some(key) => format!("{}: {}", key_js(key), sub(v)),
                        None => format!("...{}", sub(v)),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{{}}}", items)
            }
            // JS reduce passes the accumulator first; the lambda param is the
            // current element.
            Expr::Sum(arr, param, body) => format!(
                "({}).reduce((__acc, {}) => __acc + ({}), 0)",
                sub(arr),
                param,
                sub(body)
            ),
            Expr::Cond(c, t, f) => format!("(({}) ? ({}) : ({}))", sub(c), sub(t), sub(f)),
            Expr::Range(n) => format!("Array.from({{ length: {} }}, (_, __i) => __i)", sub(n)),
            Expr::Map(arr, param, body) => {
                format!("({}).map(({}) => ({}))", sub(arr), param, sub(body))
            }
            Expr::Filter(arr, param, body) => {
                format!("({}).filter(({}) => ({}))", sub(arr), param, sub(body))
            }
            Expr::Local(param) => param.clone(),
        }
    }

    fn format_parts(&self, parts: &[Value], depth: usize) -> String {
        if parts.is_empty() {
            return "\"\"".into();
        }
        if parts.len() == 1 && matches!(&parts[0], Expr::String(_)) {
            return self.js(&parts[0], depth);
        }
        let joined = parts
            .iter()
            .map(|p| self.js(p, depth))
            .collect::<Vec<_>>()
            .join(" + ");
        if matches!(&parts[0], Expr::String(_)) {
            joined
        } else {
            format!("\"\" + {joined}")
        }
    }

    fn switch_dirty_expr(
        &self,
        id: usize,
        branches: &[(Option<Value>, usize)],
        dirty_slot: Option<usize>,
    ) -> (bool, Option<String>) {
        let union_caps = self.switch_captures(branches);
        if union_caps.is_empty() {
            return (false, None);
        }
        if union_caps.len() > MAX_MASK_CAPTURES {
            return (false, Some("1".into()));
        }
        if id == 0 {
            let has_parent = self.updates.ordered();
            let src = if has_parent || dirty_slot.is_some() {
                "dirty"
            } else {
                return (false, Some("1".into()));
            };
            let mut cases = Vec::new();
            for (idx, (_, child)) in branches.iter().enumerate() {
                let caps = &self.blocks[*child].captures;
                if caps.is_empty() {
                    continue;
                }
                let expr = if *caps == union_caps {
                    src.to_string()
                } else {
                    caps.iter()
                        .enumerate()
                        .map(|(k_c, cap)| {
                            let k_u = union_caps.iter().position(|c| c == cap).unwrap();
                            let b_u = 1u32 << k_u;
                            let b_c = 1u32 << k_c;
                            if b_u == b_c {
                                format!("({src} & {b_u})")
                            } else {
                                format!("(({src} & {b_u}) ? {b_c} : 0)")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" | ")
                };
                cases.push((idx, expr));
            }
            if cases.is_empty() {
                return (has_parent, None);
            }
            if cases.len() == 1 && branches.len() == 1 {
                return (has_parent, Some(cases.into_iter().next().unwrap().1));
            }
            let mut chain = String::from("0");
            for (idx, expr) in cases.into_iter().rev() {
                chain = format!("next === {idx} ? ({expr}) : {chain}");
            }
            return (has_parent, Some(chain));
        }

        if !self.block_fine(id) {
            return (false, Some(((1u32 << union_caps.len()) - 1).to_string()));
        }

        let mut has_parent = false;
        let mut cases = Vec::new();
        for (idx, (_, child)) in branches.iter().enumerate() {
            let caps = &self.blocks[*child].captures;
            if caps.is_empty() {
                continue;
            }
            let mut terms = Vec::new();
            for (k_c, cap) in caps.iter().enumerate() {
                let b_c = 1u32 << k_c;
                if self.local_dep(id, *cap) {
                    if dirty_slot.is_some() {
                        let k_u = union_caps.iter().position(|c| c == cap).unwrap();
                        let b_u = 1u32 << k_u;
                        if b_u == b_c {
                            terms.push(format!("(local & {b_u})"));
                        } else {
                            terms.push(format!("((local & {b_u}) ? {b_c} : 0)"));
                        }
                    }
                    continue;
                }
                let m = self.slot_mask(id, *cap);
                if m != 0 {
                    has_parent = true;
                    if m == b_c {
                        terms.push(format!("(dirty & {m})"));
                    } else {
                        terms.push(format!("((dirty & {m}) ? {b_c} : 0)"));
                    }
                }
            }
            if !terms.is_empty() {
                cases.push((idx, terms.join(" | ")));
            }
        }
        if cases.is_empty() {
            return (has_parent, None);
        }
        let mut chain = String::from("0");
        for (idx, expr) in cases.into_iter().rev() {
            chain = format!("next === {idx} ? ({expr}) : {chain}");
        }
        (has_parent, Some(chain))
    }

    fn region_dirty_expr(
        &self,
        id: usize,
        child: usize,
        dirty_slot: Option<usize>,
    ) -> (bool, Option<String>) {
        let caps = &self.blocks[child].captures;
        if caps.is_empty() {
            return (false, None);
        }
        if !self.block_fine(child) {
            return (false, Some("1".into()));
        }
        if id == 0 {
            if self.updates.ordered() {
                return (true, Some("dirty".into()));
            }
            if dirty_slot.is_some() {
                return (false, Some("dirty".into()));
            }
            return (false, Some("1".into()));
        }
        if !self.block_fine(id) {
            return (false, Some(((1u32 << caps.len()) - 1).to_string()));
        }
        let mut terms = Vec::new();
        let mut has_parent = false;
        for (j, &cap) in caps.iter().enumerate() {
            if self.local_dep(id, cap) {
                continue;
            }
            let m = self.slot_mask(id, cap);
            if m != 0 {
                has_parent = true;
                let bit = 1u32 << j;
                if m == bit {
                    terms.push(format!("(dirty & {m})"));
                } else {
                    terms.push(format!("((dirty & {m}) ? {bit} : 0)"));
                }
            }
        }
        if dirty_slot.is_some() {
            terms.push("local".into());
        }
        let expr = (!terms.is_empty()).then(|| terms.join(" | "));
        (has_parent, expr)
    }

    fn update_items(&self, id: usize, needs_dirty: &[bool]) -> Vec<(Option<u32>, String)> {
        let block = &self.blocks[id];
        let js = |v| self.js(v, block.depth);
        let fine = self.block_fine(id);
        let all_bits = if fine { self.possible_bits(id) } else { 0 };
        let mut items = Vec::new();
        for (slot, value, reads) in &block.inputs {
            if fine {
                let m = self.reads_mask(id, reads);
                if m == 0 {
                    continue;
                }
                let guard = (m != all_bits).then_some(m);
                items.push((guard, format!("scope[{slot}] = {};", js(value))));
            } else {
                items.push((None, format!("scope[{slot}] = {};", js(value))));
            }
        }
        for (n, w) in block.writers.iter().enumerate() {
            let call = if needs_dirty[n] {
                format!("write{id}_{n}(scope, dirty);")
            } else {
                format!("write{id}_{n}(scope);")
            };
            if fine {
                let m = self.reads_mask(id, &w.reads);
                if m == 0 {
                    continue;
                }
                let guard = (m != all_bits).then_some(m);
                items.push((guard, call));
            } else if w.reads.iter().any(|&s| {
                !(s.block == id && ((s.index == 2 && !block.keyed) || self.local_dep(id, s)))
            }) {
                items.push((None, call));
            }
        }
        items
    }

    fn emit_block_update(&self, out: &mut String, id: usize, needs_dirty: &[bool]) {
        let block = &self.blocks[id];
        let js = |v| self.js(v, block.depth);
        let fine = self.block_fine(id);
        let all_bits = if fine { self.possible_bits(id) } else { 0 };

        let parent_derived: Vec<_> = block
            .derived
            .iter()
            .filter(|d| !fine || self.reads_mask(id, &d.reads) != 0)
            .collect();

        if parent_derived.is_empty() {
            let items = self.update_items(id, needs_dirty);
            if items.is_empty() {
                return;
            }
            let takes_dirty = items
                .iter()
                .any(|(g, s)| g.is_some() || s.contains("(scope, dirty)"));
            let sig = if takes_dirty {
                "(scope, dirty)"
            } else {
                "(scope)"
            };
            writeln!(out, "\nfunction update{id}{sig} {{").unwrap();
            let mut idx = 0;
            while idx < items.len() {
                let guard = items[idx].0;
                let mut end = idx + 1;
                while end < items.len() && items[end].0 == guard {
                    end += 1;
                }
                match guard {
                    None => {
                        for (_, stmt) in &items[idx..end] {
                            writeln!(out, "  {stmt}").unwrap();
                        }
                    }
                    Some(m) if end - idx == 1 => {
                        writeln!(out, "  if (dirty & {m}) {}", items[idx].1).unwrap();
                    }
                    Some(m) => {
                        writeln!(out, "  if (dirty & {m}) {{").unwrap();
                        for (_, stmt) in &items[idx..end] {
                            writeln!(out, "    {stmt}").unwrap();
                        }
                        out.push_str("  }\n");
                    }
                }
                idx = end;
            }
            out.push_str("}\n");
            return;
        }

        let mut body = String::new();
        for (slot, value, reads) in &block.inputs {
            if fine {
                let m = self.reads_mask(id, reads);
                if m == 0 {
                    continue;
                }
                if m != all_bits {
                    writeln!(body, "  if (dirty & {m}) scope[{slot}] = {};", js(value)).unwrap();
                } else {
                    writeln!(body, "  scope[{slot}] = {};", js(value)).unwrap();
                }
            } else {
                writeln!(body, "  scope[{slot}] = {};", js(value)).unwrap();
            }
        }

        let is_parent_derived =
            |s: Slot| s.block == id && parent_derived.iter().any(|d| d.slot == s.index);
        let cond_for = |reads: &Reads| -> Option<String> {
            if !fine {
                return None;
            }
            let mut terms = Vec::new();
            let mut other_mask = 0u32;
            for &s in reads {
                if is_parent_derived(s) {
                    terms.push(format!("changed{}", s.index));
                } else {
                    other_mask |= self.slot_mask(id, s);
                }
            }
            if other_mask == all_bits {
                return None;
            }
            if other_mask != 0 {
                terms.push(format!("(dirty & {other_mask})"));
            }
            Some(terms.join(" || "))
        };

        for d in &parent_derived {
            match cond_for(&d.reads) {
                None => {
                    writeln!(
                        body,
                        "  const next{} = {};\n  const changed{} = !Object.is(scope[{}], next{});\n  scope[{}] = next{};",
                        d.slot, js(&d.init), d.slot, d.slot, d.slot, d.slot, d.slot
                    )
                    .unwrap();
                }
                Some(cond) => {
                    writeln!(
                        body,
                        "  let changed{} = false;\n  if ({cond}) {{\n    const next = {};\n    changed{} = !Object.is(scope[{}], next);\n    scope[{}] = next;\n  }}",
                        d.slot, js(&d.init), d.slot, d.slot, d.slot
                    )
                    .unwrap();
                }
            }
        }

        for (n, w) in block.writers.iter().enumerate() {
            if fine && self.reads_mask(id, &w.reads) == 0 {
                continue;
            }
            if !fine
                && !w.reads.iter().any(|&s| {
                    !(s.block == id && ((s.index == 2 && !block.keyed) || self.local_dep(id, s)))
                })
            {
                continue;
            }
            let call = if needs_dirty[n] {
                format!("write{id}_{n}(scope, dirty);")
            } else {
                format!("write{id}_{n}(scope);")
            };
            match cond_for(&w.reads) {
                None => writeln!(body, "  {call}").unwrap(),
                Some(cond) => writeln!(body, "  if ({cond}) {call}").unwrap(),
            }
        }

        let sig = if body.contains("dirty") {
            "(scope, dirty)"
        } else {
            "(scope)"
        };
        writeln!(out, "\nfunction update{id}{sig} {{\n{body}}}").unwrap();
    }

    // Snapshot and clear all flags before writing. No runtime edge lookup:
    // dependency edges become ordinary local booleans and direct calls.
    fn emit_update(&self, out: &mut String) {
        out.push_str("\nfunction update0(scope) {\n");
        for (i, route) in self.updates.routes.iter().enumerate() {
            if let Route::Flush(slot) = route {
                writeln!(
                    out,
                    "  const changed{i} = scope[{slot}];\n  scope[{slot}] = false;"
                )
                .unwrap();
            }
        }
        for &i in &self.updates.derive {
            let b = &self.bindings[i];
            let reads = b.derived_from.as_ref().unwrap();
            writeln!(out, "  let changed{i} = false;").unwrap();
            if !reads.is_empty() {
                writeln!(out, "  if ({}) {{\n    const next = {};\n    changed{i} = !Object.is(scope[{i}], next);\n    scope[{i}] = next;\n  }}", condition(reads), self.js(&b.init, 0)).unwrap();
            }
        }
        for group in &self.updates.groups {
            let guard = condition(&group.reads);
            let call_writer = |n: usize| -> String {
                match &self.blocks[0].writers[n].target {
                    Target::Region { child, .. } => {
                        let caps = &self.blocks[*child].captures;
                        if !caps.is_empty() && self.block_fine(*child) {
                            let mask_expr = if caps.len() == 1 {
                                let cap = caps.iter().next().unwrap();
                                format!("(changed{} ? 1 : 0)", cap.index)
                            } else {
                                caps.iter()
                                    .enumerate()
                                    .map(|(k, cap)| {
                                        format!("(changed{} ? {} : 0)", cap.index, 1u32 << k)
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" | ")
                            };
                            return format!("write0_{n}(scope, {mask_expr});");
                        }
                    }
                    Target::Switch { branches, .. } => {
                        let caps = self.switch_captures(branches);
                        if !caps.is_empty() && caps.len() <= MAX_MASK_CAPTURES {
                            let mask_expr = if caps.len() == 1 {
                                let cap = caps.iter().next().unwrap();
                                format!("(changed{} ? 1 : 0)", cap.index)
                            } else {
                                caps.iter()
                                    .enumerate()
                                    .map(|(k, cap)| {
                                        format!("(changed{} ? {} : 0)", cap.index, 1u32 << k)
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" | ")
                            };
                            return format!("write0_{n}(scope, {mask_expr});");
                        }
                    }
                    Target::Text(..) => {}
                }
                format!("write0_{n}(scope);")
            };
            if let [n] = group.writers.as_slice() {
                writeln!(out, "  if ({guard}) {}", call_writer(*n)).unwrap();
            } else {
                writeln!(out, "  if ({guard}) {{").unwrap();
                for &n in &group.writers {
                    writeln!(out, "    {}", call_writer(n)).unwrap();
                }
                out.push_str("  }\n");
            }
        }
        out.push_str("}\n");
    }

    pub fn emit(&self) -> String {
        self.emit_with_runtime("./nsh-marko-rt.js")
    }

    pub fn emit_with_runtime(&self, runtime: &str) -> String {
        let needs_dirty_arg: Vec<Vec<bool>> = (0..self.blocks.len())
            .map(|id| {
                self.blocks[id]
                    .writers
                    .iter()
                    .map(|w| match &w.target {
                        Target::Region {
                            child, dirty_slot, ..
                        } => self.region_dirty_expr(id, *child, *dirty_slot).0,
                        Target::Switch {
                            branches,
                            dirty_slot,
                            ..
                        } => self.switch_dirty_expr(id, branches, *dirty_slot).0,
                        Target::Text(..) => false,
                    })
                    .collect()
            })
            .collect();
        let has_update: Vec<bool> = (0..self.blocks.len())
            .map(|id| {
                if id == 0 {
                    false
                } else {
                    let fine = self.block_fine(id);
                    let has_derived = self.blocks[id]
                        .derived
                        .iter()
                        .any(|d| !fine || self.reads_mask(id, &d.reads) != 0);
                    has_derived || !self.update_items(id, &needs_dirty_arg[id]).is_empty()
                }
            })
            .collect();

        let uses_static_text = self
            .blocks
            .iter()
            .any(|b| b.mount.iter().any(|op| matches!(op, Op::StaticText(..))));
        let uses_queue = self.updates.routes.iter().any(|r| match r {
            Route::Flush(_) => true,
            Route::Direct(ids) => !ids.is_empty(),
            Route::Derived => false,
        }) || (1..self.blocks.len()).any(|id| self.has_local_flush(id))
            || self.locals.iter().any(|l| {
                self.blocks[l.block]
                    .affected(Slot {
                        block: l.block,
                        index: l.slot,
                    })
                    .next()
                    .is_some()
            });
        let uses_write_text = self.blocks.iter().any(|b| {
            b.writers
                .iter()
                .any(|w| matches!(w.target, Target::Text(..)))
        });
        let uses_region = self.blocks.iter().any(|b| {
            b.writers
                .iter()
                .any(|w| matches!(w.target, Target::Region { .. } | Target::Switch { .. }))
        });
        let uses_reconcile = self.blocks.iter().any(|b| {
            b.writers
                .iter()
                .any(|w| matches!(w.target, Target::Region { key: None, .. }))
        });
        let uses_reconcile_keyed = self.blocks.iter().any(|b| {
            b.writers
                .iter()
                .any(|w| matches!(w.target, Target::Region { key: Some(_), .. }))
        });
        let uses_choose = self.blocks.iter().any(|b| {
            b.writers
                .iter()
                .any(|w| matches!(w.target, Target::Switch { .. }))
        });
        let uses_discard = self.blocks.iter().skip(1).any(|b| {
            b.mount.iter().any(|op| {
                matches!(
                    op,
                    Op::Insert(None, NodeRef::Scope(_))
                        | Op::Region(None, ..)
                        | Op::SwitchRegion(None, ..)
                )
            })
        });

        let mut rt_imports = Vec::new();
        if uses_queue {
            rt_imports.push("queue");
        }
        if uses_write_text {
            rt_imports.push("writeText");
        }
        if uses_region {
            rt_imports.push("region");
        }
        if uses_reconcile {
            rt_imports.push("reconcile");
        }
        if uses_reconcile_keyed {
            rt_imports.push("reconcileKeyed");
        }
        if uses_choose {
            rt_imports.push("choose");
        }
        if uses_discard {
            rt_imports.push("discard");
        }
        let mut movable: Vec<bool> = self.blocks.iter().map(|b| b.keyed).collect();
        loop {
            let mut changed = false;
            for id in 1..self.blocks.len() {
                if !movable[id] {
                    continue;
                }
                for op in &self.blocks[id].mount {
                    match op {
                        Op::Region(None, _, child) if !movable[*child] => {
                            movable[*child] = true;
                            changed = true;
                        }
                        Op::SwitchRegion(None, _, children) => {
                            for &c in children {
                                if !movable[c] {
                                    movable[c] = true;
                                    changed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let mut out = String::from("// Generated by Starko.\nimport { mount } from 'nsh';\n");
        if uses_static_text {
            out.push_str("import { element, prop, insert, text } from 'nsh:rt';\n");
        } else {
            out.push_str("import { element, prop, insert } from 'nsh:rt';\n");
        }
        if !rt_imports.is_empty() {
            writeln!(
                out,
                "import {{ {} }} from '{}';",
                rt_imports.join(", "),
                runtime.escape_default()
            )
            .unwrap();
        }
        for (i, route) in self.updates.routes.iter().enumerate() {
            if matches!(route, Route::Derived) {
                continue;
            }
            writeln!(out, "\nfunction set{i}(scope, value) {{ // {}\n  if (Object.is(scope[{i}], value)) return;\n  scope[{i}] = value;", self.bindings[i].name).unwrap();
            match route {
                Route::Flush(slot) => {
                    writeln!(out, "  scope[{slot}] = true;\n  queue(scope, update0);").unwrap()
                }
                Route::Direct(ids) => {
                    for &id in ids {
                        let entry = match self.updates.groups[id].writers.as_slice() {
                            [n] => {
                                let root_slot = Slot { block: 0, index: i };
                                match &self.blocks[0].writers[*n].target {
                                    Target::Region {
                                        child,
                                        dirty_slot: Some(ds),
                                        ..
                                    } => {
                                        if let Some(bit) = self.capture_bit(*child, root_slot) {
                                            writeln!(out, "  scope[{ds}] |= {bit};").unwrap();
                                        }
                                    }
                                    Target::Switch {
                                        branches,
                                        dirty_slot: Some(ds),
                                        ..
                                    } => {
                                        let caps = self.switch_captures(branches);
                                        if caps.len() <= MAX_MASK_CAPTURES
                                            && let Some(k) =
                                                caps.iter().position(|&s| s == root_slot)
                                        {
                                            writeln!(out, "  scope[{ds}] |= {};", 1u32 << k)
                                                .unwrap();
                                        }
                                    }
                                    _ => {}
                                }
                                format!("write0_{n}")
                            }
                            _ => format!("group0_{id}"),
                        };
                        writeln!(out, "  queue(scope, {entry});").unwrap();
                    }
                }
                Route::Derived => unreachable!(),
            }
            out.push_str("}\n");
        }
        for local in &self.locals {
            let slot = Slot {
                block: local.block,
                index: local.slot,
            };
            write!(
                out,
                "\nfunction set{}_{}(scope, value) {{ // {}\n  if (Object.is(scope[{}], value)) return;\n  scope[{}] = value;\n",
                local.block, local.slot, local.name, local.slot, local.slot
            )
            .unwrap();
            if self.has_local_flush(local.block) {
                if let Some(&flag) = self.blocks[local.block].local_dirty_flags.get(&local.slot) {
                    writeln!(
                        out,
                        "  scope[{flag}] = true;\n  queue(scope, flush{});",
                        local.block
                    )
                    .unwrap();
                }
            } else {
                // Compile-time reverse lookup: only writers of this block can read
                // the private slot, so the flush can never reach a dropped row.
                for n in self.blocks[local.block].affected(slot) {
                    match &self.blocks[local.block].writers[n].target {
                        Target::Region {
                            child,
                            dirty_slot: Some(ds),
                            ..
                        } => {
                            if let Some(bit) = self.capture_bit(*child, slot) {
                                writeln!(out, "  scope[{ds}] |= {bit};").unwrap();
                            }
                        }
                        Target::Switch {
                            branches,
                            dirty_slot: Some(ds),
                            ..
                        } => {
                            let caps = self.switch_captures(branches);
                            if caps.len() <= MAX_MASK_CAPTURES
                                && let Some(k) = caps.iter().position(|&s| s == slot)
                            {
                                writeln!(out, "  scope[{ds}] |= {};", 1u32 << k).unwrap();
                            }
                        }
                        _ => {}
                    }
                    writeln!(out, "  queue(scope, write{}_{n});", local.block).unwrap();
                }
            }
            out.push_str("}\n");
        }
        for id in 1..self.blocks.len() {
            if !self.has_local_flush(id) {
                continue;
            }
            let block = &self.blocks[id];
            let js = |v| self.js(v, block.depth);
            writeln!(out, "\nfunction flush{id}(scope) {{").unwrap();
            for (&s, &flag) in &block.local_dirty_flags {
                writeln!(
                    out,
                    "  const changed{s} = scope[{flag}];\n  scope[{flag}] = false;"
                )
                .unwrap();
            }
            for d in &block.derived {
                if !self.local_dep(
                    id,
                    Slot {
                        block: id,
                        index: d.slot,
                    },
                ) {
                    continue;
                }
                let cond = d
                    .reads
                    .iter()
                    .filter(|&&s| self.local_dep(id, s))
                    .map(|s| format!("changed{}", s.index))
                    .collect::<Vec<_>>()
                    .join(" || ");
                writeln!(
                    out,
                    "  let changed{} = false;\n  if ({cond}) {{\n    const next = {};\n    changed{} = !Object.is(scope[{}], next);\n    scope[{}] = next;\n  }}",
                    d.slot, js(&d.init), d.slot, d.slot, d.slot
                )
                .unwrap();
            }
            for (n, w) in block.writers.iter().enumerate() {
                if !w.reads.iter().any(|&s| self.local_dep(id, s)) {
                    continue;
                }
                let guard = w
                    .reads
                    .iter()
                    .filter(|&&s| self.local_dep(id, s))
                    .map(|s| format!("changed{}", s.index))
                    .collect::<Vec<_>>()
                    .join(" || ");
                let dirty_info = match &w.target {
                    Target::Region {
                        child,
                        dirty_slot: Some(ds),
                        ..
                    } => {
                        let caps = &self.blocks[*child].captures;
                        let mask = caps
                            .iter()
                            .enumerate()
                            .filter(|(_, cap)| self.local_dep(id, **cap))
                            .map(|(k, cap)| format!("(changed{} ? {} : 0)", cap.index, 1u32 << k))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        Some((*ds, mask))
                    }
                    Target::Switch {
                        branches,
                        dirty_slot: Some(ds),
                        ..
                    } => {
                        let caps = self.switch_captures(branches);
                        let mask = caps
                            .iter()
                            .enumerate()
                            .filter(|(_, cap)| self.local_dep(id, **cap))
                            .map(|(k, cap)| format!("(changed{} ? {} : 0)", cap.index, 1u32 << k))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        Some((*ds, mask))
                    }
                    _ => None,
                };
                if let Some((ds, mask)) = dirty_info
                    && !mask.is_empty()
                {
                    writeln!(
                        out,
                        "  if ({guard}) {{\n    scope[{ds}] |= {mask};\n    write{id}_{n}(scope);\n  }}"
                    )
                    .unwrap();
                } else {
                    writeln!(out, "  if ({guard}) write{id}_{n}(scope);").unwrap();
                }
            }
            out.push_str("}\n");
        }
        if self.updates.ordered() {
            self.emit_update(&mut out);
        } else {
            for (id, group) in self.updates.groups.iter().enumerate() {
                if group.writers.len() > 1 {
                    writeln!(out, "\nfunction group0_{id}(scope) {{").unwrap();
                    for n in &group.writers {
                        writeln!(out, "  write0_{n}(scope);").unwrap();
                    }
                    out.push_str("}\n");
                }
            }
        }
        for (id, block) in self.blocks.iter().enumerate() {
            let js = |v| self.js(v, block.depth);
            for (n, w) in block.writers.iter().enumerate() {
                let sig = if needs_dirty_arg[id][n] {
                    "(scope, dirty = 0)"
                } else {
                    "(scope)"
                };
                writeln!(out, "\nfunction write{id}_{n}{sig} {{").unwrap();
                match &w.target {
                    Target::Text(slot, parts) => {
                        let text = self.format_parts(parts, block.depth);
                        writeln!(out, "  writeText(scope, {slot}, {text});").unwrap();
                    }
                    Target::Region {
                        slot,
                        child,
                        source,
                        key,
                        conditional,
                        dirty_slot,
                    } => {
                        let mut values = js(source);
                        if *conditional {
                            values.push_str(" ? [true] : []");
                        }
                        let update_arg = if has_update[*child] {
                            format!("update{child}")
                        } else {
                            "null".into()
                        };
                        let (_, dirty_expr) = self.region_dirty_expr(id, *child, *dirty_slot);
                        if let Some(ds) = dirty_slot {
                            if id == 0 {
                                writeln!(out, "  const dirty = scope[{ds}];\n  scope[{ds}] = 0;")
                                    .unwrap();
                            } else {
                                writeln!(out, "  const local = scope[{ds}];\n  scope[{ds}] = 0;")
                                    .unwrap();
                            }
                        }
                        if let Some((param, key_expr)) = key {
                            let key_fn = format!("({param}) => {}", js(key_expr));
                            if let Some(dirty_arg) = dirty_expr {
                                writeln!(
                                    out,
                                    "  reconcileKeyed(scope, {slot}, {values}, {key_fn}, create{child}, {update_arg}, drop{child}, move{child}, first{child}, {dirty_arg});"
                                )
                                .unwrap();
                            } else {
                                writeln!(
                                    out,
                                    "  reconcileKeyed(scope, {slot}, {values}, {key_fn}, create{child}, {update_arg}, drop{child}, move{child}, first{child});"
                                )
                                .unwrap();
                            }
                        } else if let Some(dirty_arg) = dirty_expr {
                            writeln!(
                                out,
                                "  reconcile(scope, {slot}, {values}, create{child}, {update_arg}, drop{child}, {dirty_arg});"
                            )
                            .unwrap();
                        } else {
                            writeln!(
                                out,
                                "  reconcile(scope, {slot}, {values}, create{child}, {update_arg}, drop{child});"
                            )
                            .unwrap();
                        }
                    }
                    Target::Switch {
                        slot,
                        branches,
                        dirty_slot,
                    } => {
                        let mut chain = String::from("-1");
                        for (idx, (test, _)) in branches.iter().enumerate().rev() {
                            chain = match test {
                                Some(t) => format!("({}) ? {idx} : {chain}", js(t)),
                                None => idx.to_string(),
                            };
                        }
                        writeln!(out, "  const next = {chain};").unwrap();
                        if let Some(ds) = dirty_slot {
                            if id == 0 {
                                writeln!(out, "  const dirty = scope[{ds}];\n  scope[{ds}] = 0;")
                                    .unwrap();
                            } else {
                                writeln!(out, "  const local = scope[{ds}];\n  scope[{ds}] = 0;")
                                    .unwrap();
                            }
                        }
                        let creates = branches
                            .iter()
                            .map(|(_, c)| format!("create{c}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let updates = branches
                            .iter()
                            .map(|(_, c)| {
                                if has_update[*c] {
                                    format!("update{c}")
                                } else {
                                    "null".into()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        let drops = branches
                            .iter()
                            .map(|(_, c)| format!("drop{c}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let (_, dirty_expr) = self.switch_dirty_expr(id, branches, *dirty_slot);
                        if let Some(dirty_arg) = dirty_expr {
                            writeln!(
                                out,
                                "  choose(scope, {slot}, next, [{creates}], [{updates}], [{drops}], {dirty_arg});"
                            )
                            .unwrap();
                        } else {
                            writeln!(
                                out,
                                "  choose(scope, {slot}, next, [{creates}], [{updates}], [{drops}]);"
                            )
                            .unwrap();
                        }
                    }
                }
                out.push_str("}\n");
            }
            if id == 0 {
                writeln!(
                    out,
                    "\nfunction App() {{\n  const scope = new Array({});",
                    block.slots
                )
                .unwrap();
                for (i, b) in self.bindings.iter().enumerate() {
                    writeln!(out, "  scope[{i}] = {}; // {}", js(&b.init), b.name).unwrap();
                    if let Route::Flush(slot) = self.updates.routes[i] {
                        writeln!(out, "  scope[{slot}] = false;").unwrap();
                    }
                }
            } else {
                writeln!(out, "\nfunction create{id}(scope, parent, before) {{").unwrap();
                for &flag in block.local_dirty_flags.values() {
                    writeln!(out, "  scope[{flag}] = false;").unwrap();
                }
            }
            for &ds in &block.dirty_inits {
                writeln!(out, "  scope[{ds}] = 0;").unwrap();
            }
            let mut drop = String::new();
            for op in &block.mount {
                match op {
                    Op::Create(host, tag, class) => {
                        let decl = match host {
                            NodeRef::Scope(s) => format!("scope[{s}]"),
                            NodeRef::Local(t) => format!("const v{t}"),
                        };
                        writeln!(out, "  {decl} = element('{tag}');").unwrap();
                        if let Some(class) = class {
                            let class = serde_json::to_string(class).unwrap();
                            writeln!(out, "  prop({}, 'class', {class});", node_ref(*host))
                                .unwrap();
                        }
                    }
                    Op::Press(host, assignments) => {
                        let h = node_ref(*host);
                        writeln!(
                            out,
                            "  prop({h}, 'role', 'button');\n  prop({h}, 'onPress', () => {{"
                        )
                        .unwrap();
                        for (setter, value) in assignments {
                            match setter {
                                SetterId::Root(index) => writeln!(
                                    out,
                                    "    set{index}({}, {});",
                                    outer(block.depth),
                                    js(value)
                                )
                                .unwrap(),
                                SetterId::Local { block: owner, slot } => {
                                    let target = outer(block.depth - self.blocks[*owner].depth);
                                    writeln!(out, "    set{owner}_{slot}({target}, {});", js(value))
                                        .unwrap()
                                }
                            }
                        }
                        out.push_str("  });\n");
                    }
                    Op::Define(slot, value) => {
                        let name = self
                            .locals
                            .iter()
                            .find(|l| l.block == id && l.slot == *slot)
                            .map(|l| l.name.as_str())
                            .or_else(|| {
                                block
                                    .derived
                                    .iter()
                                    .find(|d| d.slot == *slot)
                                    .map(|d| d.name.as_str())
                            })
                            .unwrap_or("state");
                        writeln!(out, "  scope[{slot}] = {}; // {name}", js(value)).unwrap();
                    }
                    Op::StaticText(host, parts) => {
                        let text = self.format_parts(parts, block.depth);
                        writeln!(out, "  insert({}, text({text}));", node_ref(*host)).unwrap();
                    }
                    Op::Write(n) => writeln!(out, "  write{id}_{n}(scope);").unwrap(),
                    Op::Insert(Some(p), host) => {
                        writeln!(out, "  insert({}, {});", node_ref(*p), node_ref(*host)).unwrap()
                    }
                    Op::Insert(None, host) if id == 0 => {
                        writeln!(out, "  return {};", node_ref(*host)).unwrap()
                    }
                    Op::Insert(None, NodeRef::Scope(s)) => {
                        writeln!(out, "  insert(parent, scope[{s}], before);").unwrap();
                        writeln!(drop, "  discard(scope[{s}]);").unwrap();
                    }
                    Op::Insert(None, NodeRef::Local(_)) => {
                        unreachable!("top-level region node must live in scope")
                    }
                    Op::Region(Some(p), slot, _) | Op::SwitchRegion(Some(p), slot, _) => {
                        writeln!(out, "  region(scope, {slot}, {});", node_ref(*p)).unwrap()
                    }
                    Op::Region(None, slot, child) => {
                        writeln!(out, "  region(scope, {slot}, parent, before);").unwrap();
                        writeln!(drop, "  for (const row of scope[{}]) drop{child}(row);\n  discard(scope[{}]);", slot + 2, slot + 1).unwrap();
                    }
                    Op::SwitchRegion(None, slot, children) => {
                        writeln!(out, "  region(scope, {slot}, parent, before);").unwrap();
                        let drops = children
                            .iter()
                            .map(|c| format!("drop{c}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        writeln!(
                            drop,
                            "  if (scope[{}].length) ([{drops}])[scope[{}][0]](scope[{}][1]);\n  discard(scope[{}]);",
                            slot + 2,
                            slot + 2,
                            slot + 2,
                            slot + 1
                        )
                        .unwrap();
                    }
                }
            }
            out.push_str("}\n");
            if id != 0 {
                if has_update[id] {
                    self.emit_block_update(&mut out, id, &needs_dirty_arg[id]);
                }
                writeln!(
                    out,
                    "\nfunction drop{id}(scope) {{\n{drop}  scope.length = 0;\n}}"
                )
                .unwrap();
                if movable[id] {
                    let mut move_body = String::new();
                    let mut first_expr = None;
                    for op in &block.mount {
                        match op {
                            Op::Insert(None, NodeRef::Scope(s)) => {
                                writeln!(move_body, "  insert(parent, scope[{s}], before);")
                                    .unwrap();
                                first_expr.get_or_insert_with(|| format!("scope[{s}]"));
                            }
                            Op::Region(None, slot, child) => {
                                writeln!(
                                    move_body,
                                    "  for (const row of scope[{}]) move{child}(row, parent, before);\n  insert(parent, scope[{}], before);",
                                    slot + 2,
                                    slot + 1
                                )
                                .unwrap();
                                first_expr.get_or_insert_with(|| {
                                    format!(
                                        "(scope[{}].length ? first{child}(scope[{}][0]) : scope[{}])",
                                        slot + 2,
                                        slot + 2,
                                        slot + 1
                                    )
                                });
                            }
                            Op::SwitchRegion(None, slot, children) => {
                                let moves = children
                                    .iter()
                                    .map(|c| format!("move{c}"))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                let firsts = children
                                    .iter()
                                    .map(|c| format!("first{c}"))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                writeln!(
                                    move_body,
                                    "  if (scope[{}].length) ([{moves}])[scope[{}][0]](scope[{}][1], parent, before);\n  insert(parent, scope[{}], before);",
                                    slot + 2,
                                    slot + 2,
                                    slot + 2,
                                    slot + 1
                                )
                                .unwrap();
                                first_expr.get_or_insert_with(|| {
                                    format!(
                                        "(scope[{}].length ? ([{firsts}])[scope[{}][0]](scope[{}][1]) : scope[{}])",
                                        slot + 2,
                                        slot + 2,
                                        slot + 2,
                                        slot + 1
                                    )
                                });
                            }
                            _ => {}
                        }
                    }
                    let first_expr = first_expr.expect("movable block has top-level node");
                    writeln!(
                        out,
                        "\nfunction move{id}(scope, parent, before) {{\n{move_body}}}\n\nfunction first{id}(scope) {{\n  return {first_expr};\n}}"
                    )
                    .unwrap();
                }
            }
        }
        out.push_str("\nmount(App);\n");
        out
    }
}
