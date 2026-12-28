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
    if (!scope.length) continue;
    for (const write of writes) {
      if (!scope.length) break;
      write(scope);
    }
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
// Multi-branch conditional sharing one region anchor. state is [] or [branch, childScope].
export function choose(scope, slot, branch, creates, updates, drops, dirty = 0) {
  const state = scope[slot + 2];
  const prev = state.length ? state[0] : -1;
  if (prev !== branch) {
    if (prev >= 0) drops[prev](state[1]);
    if (branch >= 0) {
      const child = [scope, true, 0];
      creates[branch](child, scope[slot], scope[slot + 1]);
      state[0] = branch;
      state[1] = child;
    } else {
      state.length = 0;
    }
  } else if (branch >= 0 && dirty && updates[branch]) {
    updates[branch](state[1], dirty << 1);
  }
}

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

function lisIndices(rows) {
  const n = rows.length;
  const tails = [];
  const prev = new Int32Array(n);
  for (let i = 0; i < n; i++) {
    const row = rows[i];
    if (!row) continue;
    const pos = row[2];
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (rows[tails[mid]][2] < pos) lo = mid + 1;
      else hi = mid;
    }
    prev[i] = lo > 0 ? tails[lo - 1] : -1;
    tails[lo] = i;
  }
  let k = tails.length;
  const res = new Int32Array(k);
  let cur = k ? tails[k - 1] : -1;
  while (k-- > 0) {
    res[k] = cur;
    cur = prev[cur];
  }
  return res;
}

// Slots: parent, marker, rows (DOM order), map (key -> row).
export function reconcileKeyed(scope, slot, values, keyFn, create, update, drop, move, first, dirty = 0) {
  if (!Array.isArray(values)) throw new TypeError("<for> expects an array");
  const parent = scope[slot];
  const marker = scope[slot + 1];
  const oldRows = scope[slot + 2];
  const oldMap = scope[slot + 3] || (scope[slot + 3] = new Map());
  const len = values.length;
  if (!len) {
    for (let i = 0; i < oldRows.length; i++) drop(oldRows[i]);
    scope[slot + 2] = [];
    scope[slot + 3] = new Map();
    return;
  }
  const newKeys = new Array(len);
  const nextMap = new Map();
  for (let i = 0; i < len; i++) {
    const k = keyFn(values[i]);
    if (nextMap.has(k)) throw new Error("duplicate <for> key: " + String(k));
    newKeys[i] = k;
    nextMap.set(k, null);
  }
  const nextRows = new Array(len);
  if (!oldRows.length) {
    for (let i = 0; i < len; i++) {
      const row = [scope, values[i], i];
      create(row, parent, marker);
      nextRows[i] = row;
      nextMap.set(newKeys[i], row);
    }
    scope[slot + 2] = nextRows;
    scope[slot + 3] = nextMap;
    return;
  }
  let survived = 0;
  let moved = false;
  let maxPos = -1;
  for (let i = 0; i < len; i++) {
    const row = oldMap.get(newKeys[i]);
    if (row) {
      nextRows[i] = row;
      survived++;
      const pos = row[2];
      if (pos < maxPos) moved = true;
      else maxPos = pos;
    }
  }
  if (survived < oldRows.length) {
    for (const [k, row] of oldMap) {
      if (!nextMap.has(k)) drop(row);
    }
  }
  const lis = moved ? lisIndices(nextRows) : null;
  let lisTail = lis ? lis.length - 1 : -1;
  let anchor = marker;
  for (let i = len - 1; i >= 0; i--) {
    const k = newKeys[i];
    const item = values[i];
    let row = nextRows[i];
    if (!row) {
      row = [scope, item, i];
      create(row, parent, anchor);
    } else {
      if (lis) {
        if (lisTail >= 0 && lis[lisTail] === i) lisTail--;
        else move(row, parent, anchor);
      }
      const itemChanged = !Object.is(row[1], item);
      const indexChanged = row[2] !== i;
      if (itemChanged) row[1] = item;
      if (indexChanged) row[2] = i;
      const bits = (dirty << 2) | (indexChanged ? 2 : 0) | (itemChanged ? 1 : 0);
      if (bits && update) update(row, bits);
    }
    nextRows[i] = row;
    nextMap.set(k, row);
    anchor = first(row);
  }
  scope[slot + 2] = nextRows;
  scope[slot + 3] = nextMap;
}
