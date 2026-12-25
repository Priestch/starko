import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import test from 'node:test';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from './build.mjs';

const file = name => resolve(import.meta.dirname, `${name}.marko`);

test('the JSON preserves all five edges, even when the definitions are shared', () => {
  const syntax = collect(file('Pair'));
  assert.equal(syntax.version, 2);
  const calls = syntax.root.view.filter(n => n.call).map(n => n.call);
  assert.deepEqual(calls, ['a', 'b'].map(read => ({ tag: 'level-one', value: { read } })));
  const path = ['level-one', 'level-two', 'level-three', 'level-four', 'leaf-value'];
  assert.equal(Object.keys(syntax.modules).length, path.length);
  for (const [i, tag] of path.entries()) {
    const next = path[i + 1];
    const root = next ? { call: { tag: next, value: { input: 'value' } } } : { text: [{ input: 'value' }] };
    assert.deepEqual(syntax.modules[tag], { declarations: [], root });
  }
  assert.deepEqual(collect(file('Direct')).modules, {});
});

test('component syntax is opt-in and never silently discards extra behavior', () => {
  const ast = source => parse(source, file('probe'));
  assert.throws(() => normalize(ast('<level-one value=a/>')), SyntaxError);
  for (const source of [
    '<level-one value=a extra=b/>',
    '<level-one value=a>Child</level-one>',
    '<level-one value=(input.value + 1)/>',
    '<level-one value=input["value"]/>',
    '<level-one value=other.value/>',
    '<level-one value:=a/>',
    '<level-one ...input/>',
  ]) {
    assert.throws(() => normalize(ast(source), new Set()), SyntaxError, source);
  }
});
