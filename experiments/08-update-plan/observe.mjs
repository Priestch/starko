// Count JS work separately from NSH mount items. Run the generated code and
// real queue in memory; the host stub only records buttons and raw text writes.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

function patch(source, anchor, replacement) {
  assert.equal(source.split(anchor).length, 2, `check probe anchor: ${anchor}`);
  return source.replace(anchor, replacement);
}
const read = name => readFileSync(new URL(name, import.meta.url), 'utf8');
let runtime = read('../../nsh-marko-rt.js');
runtime = patch(runtime, '  writes.add(write);', `  trace.request++;
  const size = writes.size;
  writes.add(write);
  if (writes.size !== size) trace.enqueue++;`);
runtime = patch(runtime, '      if (!scope.length) break;\n      write(scope);',
  '      if (!scope.length) break;\n      trace.run++; write(scope);');
runtime = patch(runtime, '  if (scope[slot + 2] === value) return;',
  '  trace.writes.push(value); if (scope[slot + 2] === value) return;');

function open(name) {
  const buttons = new Map();
  const trace = {};
  const reset = () => Object.assign(trace, { request: 0, enqueue: 0, run: 0, writes: [], changes: [] });
  reset();
  const source = `${runtime}\n${read(`./${name}.js`)}`.replace(/^import .*;$/gm, '').replace(/^export function /gm, 'function ');
  runInNewContext(source, {
    trace, queueMicrotask, mount: app => app(), element: () => ({}),
    prop: (node, key, value) => { node[key] = value; },
    text(value) { trace.changes.push(value); return { label: value }; },
    insert(parent, node) {
      if (parent.onPress) buttons.set(node.label, parent.onPress);
      parent.label = node.label;
    },
  });
  assert.deepEqual([trace.request, trace.enqueue, trace.run], [0, 0, 0]);
  assert.ok(trace.writes.length > 0 && trace.writes.every(w => trace.changes.includes(w)));
  return async (label, requests, writes, changes = writes) => {
    reset();
    buttons.get(label)();
    assert.equal(trace.writes.length, 0, 'only the state changes synchronously');
    await Promise.resolve();
    console.log(`${name}.${label}`, JSON.stringify(trace));
    assert.deepEqual(trace, { request: requests, enqueue: 1, run: 1, writes, changes });
  };
}

const press = open('Intersection');
await press('Batch', 3, ['Sum: 14', 'Diff: 8']);
await press('Both', 2, ['Sum: 16', 'Diff: 8'], ['Sum: 16']);
await press('A', 1, ['Sum: 17', 'Diff: 7']);
await press('B', 1, ['Sum: 18', 'Diff: 8']);
const retained = open('Retained');
await retained('Batch', 4, ['Sum: 14', 'Double: 28', 'Seen: 11']);
await retained('Balance', 3, ['Seen: 14']);
await retained('Batch', 3, ['Sum: 17', 'Double: 34']);
