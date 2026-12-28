// Count JS-side writeText and row update() calls for Experiment 14 Cart.js.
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
  '      if (bits && update) update(rows[i], bits);',
  '      if (bits && update) { trace.updates++; update(rows[i], bits); }',
);
runtime = patch(
  runtime,
  '  } else if (branch >= 0 && dirty && updates[branch]) {',
  '  } else if (branch >= 0 && dirty && updates[branch]) { trace.updates++;',
);

function open(rel) {
  const buttons = new Map();
  const trace = {};
  const reset = () => Object.assign(trace, { updates: 0, writes: [], changes: [] });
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

const press = open('experiments/14-components/Cart.js');

// 1. 立减 +10: only discount-dependent net texts and summary total update; name, price*qty, and edits are skipped.
const tDiscount = await press('立减 +10');
assert.deepEqual(tDiscount, {
  updates: 4,
  writes: ['¥389', '¥2588', '满额免邮 · 合计 ¥2977'],
  changes: ['¥389', '¥2588', '满额免邮 · 合计 ¥2977'],
});

// 2. + on row 0: edits++ + onInc() together; row 1 is untouched (0 updates on row 1), count stays 2.
const tInc = await press('+', 0);
assert.deepEqual(tInc, {
  updates: 3,
  writes: ['已改 1 次', '机械键盘', '¥399 × 2', '¥788', '满额免邮 · 合计 ¥3376'],
  changes: ['已改 1 次', '¥399 × 2', '¥788', '满额免邮 · 合计 ¥3376'],
});

// 3. ✕ on row 1: drops row 1 and switches <else-if> to <else> ("标准运费").
const tRemove1 = await press('✕', 1);
assert.deepEqual(tRemove1, {
  updates: 1,
  writes: ['共 1 件', '标准运费 · 合计 ¥788'],
  changes: ['共 1 件', '标准运费 · 合计 ¥788'],
});

// 4. ✕ on row 0 (with touched local state): switches <else> -> <if> empty cart and <if> "空车".
const tRemove0 = await press('✕', 0);
assert.deepEqual(tRemove0, {
  updates: 0,
  writes: ['共 0 件'],
  changes: ['购物车空空如也', '共 0 件', '空车'],
});

console.log('14 Cart.js:', JSON.stringify({ '立减 +10': tDiscount, '+ row0': tInc, '✕ row1': tRemove1, '✕ row0': tRemove0 }));
