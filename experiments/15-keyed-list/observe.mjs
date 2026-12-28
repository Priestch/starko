// Count JS-side move(), update() and writeText() calls for keyed KeyedCart.js.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { runInNewContext } from 'node:vm';

const root = resolve(import.meta.dirname, '../..');
const read = rel => readFileSync(resolve(root, rel), 'utf8');

function patch(source, anchor, replacement) {
  assert.equal(source.split(anchor).length, 2, `check probe anchor: ${anchor}`);
  return source.replace(anchor, replacement);
}

let runtime = read('nsh-marko-rt.js');
runtime = patch(
  runtime,
  '  if (scope[slot + 2] === value) return;',
  '  trace.writes.push(value); if (scope[slot + 2] === value) return;',
);
runtime = patch(
  runtime,
  '        else move(row, parent, anchor);',
  '        else { trace.moves++; move(row, parent, anchor); }',
);
runtime = patch(
  runtime,
  '      if (bits && update) update(row, bits);\n    }\n    nextRows[i] = row;',
  '      if (bits && update) { trace.updates++; update(row, bits); }\n    }\n    nextRows[i] = row;',
);

function open(rel) {
  const buttons = new Map();
  const trace = {};
  const reset = () => Object.assign(trace, { moves: 0, updates: 0, writes: [], changes: [] });
  reset();
  const source = `${runtime}\n${read(rel)}`
    .replace(/^import .* from ['"].*['"];$/gm, '')
    .replace(/^export function /gm, 'function ');
  runInNewContext(source, {
    trace,
    queueMicrotask,
    mount: app => app(),
    element: () => ({}),
    prop: (node, key, value) => {
      node[key] = value;
    },
    text(value) {
      trace.changes.push(value);
      return { label: value };
    },
    insert(parent, node) {
      if (parent.onPress) {
        let list = buttons.get(node.label);
        if (!list) buttons.set(node.label, (list = []));
        list.push(parent.onPress);
      }
      parent.label = node.label;
    },
  });
  return async (label, nth = 0) => {
    reset();
    const list = buttons.get(label);
    assert.ok(list && list[nth], `missing button ${label} #${nth}`);
    list[nth]();
    await Promise.resolve();
    return { ...trace };
  };
}

const press = open('experiments/15-keyed-list/KeyedCart.js');

// 1. + on row 1 (显示器): only row 1 updates (item bit), footer total updates; 0 moves.
const tInc = await press('+', 1);
assert.deepEqual(tInc, {
  moves: 0,
  updates: 1,
  writes: ['改 1', '显示器', '¥3907', '共 3 项', '合计 ¥4375'],
  changes: ['改 1', '¥3907', '合计 ¥4375'],
});

// 2. ✕ on row 0 (机械键盘): 0 moves! Surviving rows ONLY update #1, #2 (index bit), ZERO name/net calls.
const tRem = await press('✕', 0);
assert.deepEqual(tRem, {
  moves: 0,
  updates: 2,
  writes: ['#2', '#1', '共 2 项', '合计 ¥3966'],
  changes: ['#2', '#1', '共 2 项', '合计 ¥3966'],
});

// 3. Prepend: 0 moves! New row creates at #1, surviving rows ONLY update #2, #3.
const tPrepend = await press('Prepend');
assert.deepEqual(tPrepend, {
  moves: 0,
  updates: 2,
  writes: ['#3', '#2', '#1', '扩展坞', '改 0', '¥209', '共 3 项', '合计 ¥4175'],
  changes: ['#3', '#2', '#1', '扩展坞', '改 0', '¥209', '+', '✕', '共 3 项', '合计 ¥4175'],
});

// 4. Swap first two: 1 move! Only #1 and #2 call writeText.
const tSwap = await press('Swap');
assert.deepEqual(tSwap, {
  moves: 1,
  updates: 2,
  writes: ['#2', '#1', '共 3 项'],
  changes: ['#2', '#1'],
});

// 5. Reverse 3 rows: 2 moves! Only #1 and #3 call writeText (#2 stays at #2).
const tRev = await press('Reverse');
assert.deepEqual(tRev, {
  moves: 2,
  updates: 2,
  writes: ['#3', '#1', '共 3 项'],
  changes: ['#3', '#1'],
});

// 6. Tax+1: 0 moves! Only 3 net prices and total call writeText (ZERO #pos, name, or 改).
const tTax = await press('Tax+1');
assert.deepEqual(tTax, {
  moves: 0,
  updates: 3,
  writes: ['¥3908', '¥210', '¥60', '合计 ¥4178'],
  changes: ['¥3908', '¥210', '¥60', '合计 ¥4178'],
});

// 7. Duplicate key throws synchronously during reconcileKeyed.
assert.throws(() => {
  const scope = [{}, {}, [], null];
  const rt = runtime.replace(/^import .* from ['"].*['"];$/gm, '').replace(/^export function /gm, 'function ');
  runInNewContext(`${rt}\nreconcileKeyed(scope, 0, [{ id: 'a' }, { id: 'a' }], x => x.id, () => {}, null, () => {}, () => {}, () => {});`, { scope });
}, /duplicate <for> key: a/);

// 8. Direct reconcileKeyed LIS & DOM-order assertions: SwapEnds(200), mixed insert+delete+reorder, Clear & Rebuild.
{
  const trace = { moves: 0, updates: 0, writes: [], creates: 0, drops: 0 };
  const rt = runtime.replace(/^import .* from ['"].*['"];$/gm, '').replace(/^export function /gm, 'function ');
  const dom = [];
  const marker = { id: '__marker__' };
  dom.push(marker);
  const scope = [{}, marker, [], null];
  const insertBefore = (node, before) => {
    const oldIdx = dom.indexOf(node);
    if (oldIdx >= 0) dom.splice(oldIdx, 1);
    const beforeIdx = before ? dom.indexOf(before) : dom.length;
    assert.ok(beforeIdx >= 0, 'missing anchor in simulated DOM');
    dom.splice(beforeIdx, 0, node);
  };
  const ctx = { trace, scope, dom, marker, insertBefore };
  runInNewContext(
    `${rt}
function run(items) {
  reconcileKeyed(
    scope,
    0,
    items,
    x => x,
    (row, _p, before) => { trace.creates++; row[3] = { id: row[1] }; insertBefore(row[3], before); },
    () => {},
    row => { trace.drops++; const idx = dom.indexOf(row[3]); if (idx >= 0) dom.splice(idx, 1); },
    (row, _p, before) => { insertBefore(row[3], before); },
    row => row[3],
  );
}
this.run = run;`,
    ctx,
  );
  const resetCounts = () => {
    trace.moves = 0;
    trace.updates = 0;
    trace.creates = 0;
    trace.drops = 0;
  };
  const domOrder = () => dom.filter(n => n !== marker).map(n => n.id);

  // 8a. 200-item SwapEnds: only 2 moves and 2 updates, exact DOM order.
  const arr200 = Array.from({ length: 200 }, (_, i) => i);
  ctx.run(arr200);
  assert.equal(trace.creates, 200);
  assert.deepEqual(domOrder(), arr200);

  resetCounts();
  const swapped200 = [199, ...arr200.slice(1, 199), 0];
  ctx.run(swapped200);
  assert.equal(trace.moves, 2, 'SwapEnds on 200 rows should perform only 2 moves');
  assert.equal(trace.updates, 2, 'SwapEnds on 200 rows should update only the 2 swapped rows');
  assert.equal(trace.creates, 0);
  assert.equal(trace.drops, 0);
  assert.deepEqual(domOrder(), swapped200);

  // 8b. Mixed insert + delete + reorder: ['a','b','c','d','e'] -> ['x','e','y','b','c','a']
  // LIS is ['b','c']; only 'e' and 'a' move (2 moves), 'd' drops (1), 'x','y' create (2).
  ctx.run([]);
  resetCounts();
  ctx.run(['a', 'b', 'c', 'd', 'e']);
  assert.deepEqual(domOrder(), ['a', 'b', 'c', 'd', 'e']);

  resetCounts();
  ctx.run(['x', 'e', 'y', 'b', 'c', 'a']);
  assert.equal(trace.moves, 2);
  assert.equal(trace.drops, 1);
  assert.equal(trace.creates, 2);
  assert.deepEqual(domOrder(), ['x', 'e', 'y', 'b', 'c', 'a']);

  // 8c. Clear & Rebuild: all rows dropped on clear, recreated cleanly on rebuild with 0 moves.
  resetCounts();
  ctx.run([]);
  assert.equal(trace.drops, 6);
  assert.equal(trace.moves, 0);
  assert.deepEqual(domOrder(), []);

  resetCounts();
  ctx.run(['a', 'b', 'c']);
  assert.equal(trace.creates, 3);
  assert.equal(trace.moves, 0);
  assert.deepEqual(domOrder(), ['a', 'b', 'c']);
}

console.log('15 KeyedCart.js:', JSON.stringify({ '+ row1': tInc, '✕ row0': tRem, Prepend: tPrepend, Swap: tSwap, Reverse: tRev, 'Tax+1': tTax }));
