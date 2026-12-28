import { element, insert, prop, text } from "nsh:rt";

// State changes synchronously; only the compiler-selected writes are deferred.
let pending = new Map();
export function queue(scope, write) {
  if (!pending.size) queueMicrotask(flush);
  let writes = pending.get(scope);
  if (!writes) pending.set(scope, writes = new Set());
  writes.add(write);
}

function flush() {
  const batch = pending;
  pending = new Map();
  for (const [scope, writes] of batch) {
    for (const write of writes) write(scope);
  }
}

// NSH 0.11 has no static remove. Reparent into a short-lived detached host.
// Dropping its last JS reference releases it and unlinks its children.
export function discard(node, tag = "view") {
  insert(element(tag), node);
}

// Slots: mounted Text host, raw child, last rendered string. This preserves the
// host (one Text mount item), but replacing the raw child is NOT one SetText op.
export function writeText(scope, slot, value) {
  if (scope[slot + 2] === value) return;
  if (scope[slot + 1]) discard(scope[slot + 1], "text");
  scope[slot + 1] = text(value);
  insert(scope[slot], scope[slot + 1]);
  scope[slot + 2] = value;
}

// Slots: parent, end marker, live child scopes. A hidden marker preserves the
// insertion point even when adjacent regions are both empty.
export function region(scope, slot, parent, before) {
  scope[slot] = parent;
  const marker = scope[slot + 1] = element("view");
  prop(marker, "class", "hidden");
  insert(parent, marker, before);
  scope[slot + 2] = [];
}

// An if is a zero/one-row region. Unkeyed for rows keep their native nodes by
// position. Each repeated block has a flat [outer, item, index, ...nodes] scope.
export function reconcile(scope, slot, values, create, update, drop, dirty = 0) {
  if (!Array.isArray(values)) throw new TypeError("<for> expects an array");
  const rows = scope[slot + 2];
  while (rows.length > values.length) drop(rows.pop());
  for (let i = 0; i < values.length; i++) {
    const item = values[i];
    if (i === rows.length) {
      const row = [scope, item, i];
      create(row, scope[slot], scope[slot + 1]);
      rows.push(row);
    } else {
      const changed = !Object.is(rows[i][1], item);
      if (changed) rows[i][1] = item;
      const bits = (dirty << 1) | (changed ? 1 : 0);
      if (bits && update) update(rows[i], bits);
    }
  }
}
