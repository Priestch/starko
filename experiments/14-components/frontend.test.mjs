import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const dir = import.meta.dirname;
const syntax = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 5);

test('v5 normalizes else-if/else chains, multi-props and callback forwarding', () => {
  const doc = collect(resolve(dir, 'Cart.marko'), 5);
  assert.equal(doc.version, 5);
  const rootIf = doc.root.styled.host.view[1].if;
  assert.equal(rootIf.branches.length, 1);
  assert.equal(rootIf.branches[0].test, undefined);
  const rowCall = rootIf.branches[0].body[0].for.body[0].instance;
  assert.deepEqual(Object.keys(rowCall.props).sort(), ['currency', 'discount', 'item']);
  assert.deepEqual(Object.keys(rowCall.events).sort(), ['onDec', 'onInc', 'onRemove']);
  const summaryCall = doc.root.styled.host.view[2].instance;
  assert.deepEqual(Object.keys(summaryCall.props).sort(), ['count', 'currency', 'total']);
  assert.deepEqual(Object.keys(summaryCall.events).sort(), ['onAdd', 'onDiscount']);
});

test('v5 rejects invalid else chains and callback arguments', () => {
  for (const src of [
    '<View><else><Text>x</Text></else></View>',
    '<View><else-if=a><Text>x</Text></else-if></View>',
    '<View><if=a><Text>1</Text></if><else><Text>2</Text></else><else><Text>3</Text></else></View>',
    '<View><if=a><Text>1</Text></if><else><Text>2</Text></else><else-if=b><Text>3</Text></else-if></View>',
    '<View><Button onPress() { input.onInc(1) }>+</Button></View>',
  ]) {
    assert.throws(() => syntax(src), SyntaxError, src);
  }
});
