//! 后端只接收已绑定的 IR，不再查询变量名或重新分析源码。
use crate::ir::{NodeRef, Op, Program, Reads, SetterId, Slot, Target, Value};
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
            if cap.block == id && self.is_local(id, cap.index) {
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
            } else if w
                .reads
                .iter()
                .any(|&s| !(s.block == id && (s.index == 2 || self.is_local(id, s.index))))
            {
                items.push((None, call));
            }
        }
        items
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
                if let Target::Region { child, .. } = &self.blocks[0].writers[n].target {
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
                        Target::Text(..) => false,
                    })
                    .collect()
            })
            .collect();
        let update_bodies: Vec<Vec<(Option<u32>, String)>> = (0..self.blocks.len())
            .map(|id| {
                if id == 0 {
                    Vec::new()
                } else {
                    self.update_items(id, &needs_dirty_arg[id])
                }
            })
            .collect();
        let has_update: Vec<bool> = update_bodies.iter().map(|b| !b.is_empty()).collect();

        let uses_static_text = self
            .blocks
            .iter()
            .any(|b| b.mount.iter().any(|op| matches!(op, Op::StaticText(..))));
        let uses_queue = self.updates.routes.iter().any(|r| match r {
            Route::Flush(_) => true,
            Route::Direct(ids) => !ids.is_empty(),
            Route::Derived => false,
        }) || self.locals.iter().any(|l| {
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
                .any(|w| matches!(w.target, Target::Region { .. }))
        });
        let uses_discard = self.blocks.iter().skip(1).any(|b| {
            b.mount.iter().any(|op| {
                matches!(
                    op,
                    Op::Insert(None, NodeRef::Scope(_)) | Op::Region(None, ..)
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
            rt_imports.push("reconcile");
        }
        if uses_discard {
            rt_imports.push("discard");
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
                                if let Target::Region {
                                    child,
                                    dirty_slot: Some(ds),
                                    ..
                                } = &self.blocks[0].writers[*n].target
                                    && let Some(bit) =
                                        self.capture_bit(*child, Slot { block: 0, index: i })
                                {
                                    writeln!(out, "  scope[{ds}] |= {bit};").unwrap();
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
            // Compile-time reverse lookup: only writers of this block can read
            // the private slot, so the flush can never reach a dropped row.
            for n in self.blocks[local.block].affected(slot) {
                if let Target::Region {
                    child,
                    dirty_slot: Some(ds),
                    ..
                } = &self.blocks[local.block].writers[n].target
                    && let Some(bit) = self.capture_bit(*child, slot)
                {
                    writeln!(out, "  scope[{ds}] |= {bit};").unwrap();
                }
                writeln!(out, "  queue(scope, write{}_{n});", local.block).unwrap();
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
                        if let Some(dirty_arg) = dirty_expr {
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
                                // Local state lives in this very scope: no walk.
                                SetterId::Local { block, slot } => {
                                    writeln!(out, "    set{block}_{slot}(scope, {});", js(value))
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
                    Op::Region(Some(p), slot, _) => {
                        writeln!(out, "  region(scope, {slot}, {});", node_ref(*p)).unwrap()
                    }
                    Op::Region(None, slot, child) => {
                        writeln!(out, "  region(scope, {slot}, parent, before);").unwrap();
                        writeln!(drop, "  for (const row of scope[{}]) drop{child}(row);\n  discard(scope[{}]);", slot + 2, slot + 1).unwrap();
                    }
                }
            }
            out.push_str("}\n");
            if id != 0 {
                if has_update[id] {
                    let items = &update_bodies[id];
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
                }
                writeln!(
                    out,
                    "\nfunction drop{id}(scope) {{\n{drop}  scope.length = 0;\n}}"
                )
                .unwrap();
            }
        }
        out.push_str("\nmount(App);\n");
        out
    }
}
