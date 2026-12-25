import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const dir = import.meta.dirname;
const syntax = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 4);

test('objects, members, indexing and sum stay symbolic; locals mark lambda params', () => {
  const { declarations } = syntax(
    '<let/a={ n: 1, ...b }/><Text>x</Text>', // trailing spread after a key
  );
  assert.deepEqual(declarations[0].init, {
    object: [{ key: 'n', value: { number: 1 } }, { spread: { read: 'b' } }],
  });
  const { root } = syntax('<Text>${a[b].c * sum(a, item => item.n)}</Text>');
  assert.deepEqual(root.text, [{ value: {
    mul: [
      { member: [{ index: [{ read: 'a' }, { read: 'b' }] }, 'c'] },
      { sum: [{ read: 'a' }, 'item', { member: [{ local: 'item' }, 'n'] }] },
    ],
  } }]);
  // The param shadows the outer binding of the same name.
  const shadow = syntax('<let/item=1/><Text>${sum(a, item => item)}</Text>');
  assert.deepEqual(shadow.declarations[0].init, { number: 1 });
  assert.deepEqual(shadow.root.text, [{ value: { sum: [{ read: 'a' }, 'item', { local: 'item' }] } }]);
});

test('the real cart keeps objects, sums and the item prop symbolic', () => {
  const doc = collect(resolve(dir, 'Cart.marko'), 4);
  assert.deepEqual(doc.declarations[0].init.array[0].object[0], { key: 'name', value: { string: '机械键盘' } });
  assert.deepEqual(doc.declarations[1].init, {
    sum: [{ read: 'items' }, 'item', {
      mul: [{ member: [{ local: 'item' }, 'price'] }, { member: [{ local: 'item' }, 'qty'] }],
    }],
  });
  const row = doc.root.styled.host.view[2].for.body[0].styled.host.view[0].instance;
  assert.deepEqual(row, { tag: 'cart-item', item: { read: 'item' } });
  // The name text: a member chain rooted at the input prop.
  const name = doc.modules['cart-item'].root.styled.host.view[0].styled.host.view[0].styled.host.text;
  assert.deepEqual(name, [{ value: { member: [{ input: ['item'] }, 'name'] } }]);
  const subtotal = doc.modules['cart-item'].root.styled.host.view[1].styled.host.text;
  assert.deepEqual(subtotal, [
    { literal: '¥' },
    { value: { mul: [{ member: [{ input: ['item'] }, 'price'] }, { member: [{ input: ['item'] }, 'qty'] }] } },
  ]);
});

test('reject malformed data shapes instead of guessing', () => {
  for (const src of [
    '<Text>${a[-1.5]}</Text>',
    '<Text>${a.slice(0, 1, 2)}</Text>',
    '<Text>${sum(a)}</Text>',
    '<Text>${sum(a, x => { return x })}</Text>',
    '<Text>${sum(a, x, y => x)}</Text>',
    '<Text>${({ [k]: 1 })}</Text>',
    '<Text>${a.b()}</Text>',
    '<Text>${a?.b}</Text>',
    '<let/a={ n: 1, m() {} }/>',
    '<View><cart-item item=a/></View>',
    '<View><cart-item item=a title="A"/></View>',
  ]) assert.throws(() => syntax(src), SyntaxError, src);
});
