// Count JS-side writeText and row update() calls in memory.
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

// 1. RustControlFlow.js
{
  const press = open('RustControlFlow.js');
  const t1 = await press('+2');
  assert.deepEqual(t1, { updates: 3, writes: ['Count: 2'], changes: ['Count: 2', 'Selected'] });
  const t2 = await press('Add');
  assert.deepEqual(t2, { updates: 1, writes: ['Rows: 3', '2: 3', 'Pick 3'], changes: ['Rows: 3', '2: 3', 'Pick 3'] });
  const t3 = await press('Swap');
  assert.deepEqual(t3, {
    updates: 3,
    writes: ['Rows: 2', '0: 2', 'Pick 2', '1: 1', 'Pick 1'],
    changes: ['Rows: 2', '0: 2', 'Pick 2', 'Selected', '1: 1', 'Pick 1'],
  });
  console.log('RustControlFlow.js:', JSON.stringify({ '+2': t1, Add: t2, Swap: t3 }));
}

// 2. experiments/09-control-flow/Mixed.js
{
  const press = open('experiments/09-control-flow/Mixed.js');
  const t1 = await press('Pick 1 (0)');
  assert.deepEqual(t1, {
    updates: 3,
    writes: ['Rows: 2, selected: 1', 'Selected 1 of 2'],
    changes: ['Rows: 2, selected: 1', 'Selected 1 of 2'],
  });
  const t2 = await press('Add 3');
  assert.deepEqual(t2, {
    updates: 4,
    writes: [
      'Rows: 3, selected: 1',
      'Add 4',
      'Set 1 (0)',
      'Selected 1 of 3',
      'Set 2 (1)',
      'Set 3 (2)',
    ],
    changes: [
      'Rows: 3, selected: 1',
      'Add 4',
      'Set 1 (0)',
      'Selected 1 of 3',
      'Set 2 (1)',
      'Set 3 (2)',
    ],
  });
  console.log('Mixed.js:', JSON.stringify({ 'Pick 1 (0)': t1, 'Add 3': t2 }));
}

// 3. experiments/10-dynamic-components/Rows.js
{
  const press = open('experiments/10-dynamic-components/Rows.js');
  const t1 = await press('Swap');
  assert.deepEqual(t1, { updates: 2, writes: ['2', '1'], changes: ['2', '1'] });
  console.log('Rows.js:', JSON.stringify({ Swap: t1 }));
}

// 4. experiments/13-region-slicing/Slice.js
{
  const press = open('experiments/13-region-slicing/Slice.js');
  const tTax = await press('Tax+1');
  assert.deepEqual(tTax, {
    updates: 3,
    writes: ['含税 ¥410', '含税 ¥140'],
    changes: ['含税 ¥410', '含税 ¥140'],
  });
  const tSel = await press('Select 1');
  assert.deepEqual(tSel, { updates: 3, writes: [], changes: ['已选中'] });
  const tAdd = await press('Add');
  assert.deepEqual(tAdd, {
    updates: 1,
    writes: ['共 3 项', '线材', '赞 0', '含税 ¥60'],
    changes: ['共 3 项', '线材', '赞 0', '+赞', '含税 ¥60'],
  });
  const tEdit = await press('Edit 0');
  assert.deepEqual(tEdit, {
    updates: 2,
    writes: ['共 3 项', '客制化键盘', '含税 ¥610'],
    changes: ['客制化键盘', '含税 ¥610'],
  });
  const tLike = await press('+赞', 0);
  assert.deepEqual(tLike, { updates: 0, writes: ['赞 1'], changes: ['赞 1'] });
  console.log('Slice.js:', JSON.stringify({ 'Tax+1': tTax, 'Select 1': tSel, Add: tAdd, 'Edit 0': tEdit, '+赞': tLike }));
}
