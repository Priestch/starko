import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const dir = import.meta.dirname;
const syntax5 = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 5);
const syntax4 = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 4);

test('v5 normalizes range, map, filter and ternary expressions', () => {
  const doc = collect(resolve(dir, 'Scale200.marko'), 5);
  assert.equal(doc.declarations[0].init.map[0].range.number, 200);
  assert.ok(doc.declarations[4].init.cond);
  assert.ok(doc.declarations[4].init.cond[1].filter);

  const nested = syntax5('<Text>${sum(map(range(n), i => i * 2), y => y + 1)}</Text>');
  assert.deepEqual(nested.root.text[0].value, {
    sum: [
      { map: [{ range: { read: 'n' } }, 'i', { mul: [{ local: 'i' }, { number: 2 }] }] },
      'y',
      { add: [{ local: 'y' }, { number: 1 }] },
    ],
  });
});

test('rejects v5 collection expressions in v4 and malformed lambdas', () => {
  for (const src of [
    '<Text>${range(1, 2)}</Text>',
    '<Text>${map(a, x => { return x })}</Text>',
    '<Text>${filter(a)}</Text>',
  ]) {
    assert.throws(() => syntax5(src), SyntaxError, src);
  }
  for (const src of [
    '<Text>${range(3)}</Text>',
    '<Text>${a ? 1 : 2}</Text>',
    '<Text>${map(a, x => x)}</Text>',
    '<Text>${filter(a, x => x)}</Text>',
  ]) {
    assert.throws(() => syntax4(src), SyntaxError, src);
  }
});
