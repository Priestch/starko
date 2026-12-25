import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const dir = import.meta.dirname;
const syntax = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 4);

test('normalize current value attributes and legacy tag arguments to the same condition', () => {
  const wrap = tag => `<View>${tag}<Text>yes</Text></if></View>`;
  const value = syntax(wrap('<if=show>'));
  assert.deepEqual(value.root.view[0].if.test, { read: 'show' });
  assert.deepEqual(syntax(wrap('<if(show)>')), value);
  assert.deepEqual(syntax(wrap('<if=(n % 2 !== 0)>')).root.view[0].if.test,
    { ne: [{ rem: [{ read: 'n' }, { number: 2 }] }, { number: 0 }] });
});

test('real ControlFlow keeps parameters, array operations, dynamic label and event read symbolic', () => {
  const { declarations, root } = collect(resolve(dir, '../../ControlFlow.marko'), 4);
  assert.deepEqual(declarations[2].init, { bool: true });
  const children = root.styled.host.view;
  assert.deepEqual(children[3].button.actions[0].value.array[0], { spread: { read: 'items' } });
  assert.deepEqual(children[4].button.actions[0].value, {
    slice: [{ read: 'items' }, { number: 0 }, { sub: [{ number: 0 }, { number: 1 }] }],
  });
  const loop = children[6].if.body[1].for;
  assert.deepEqual(loop.params, ['item', 'i']);
  assert.deepEqual(loop.source, { read: 'items' });
  const button = loop.body[0].styled.host.view[1].button;
  assert.deepEqual(button.title, [{ value: { add: [{ string: 'Pick ' }, { read: 'item' }] } }]);
  assert.deepEqual(button.actions, [{ target: 'count', value: { read: 'item' } }]);
});

test('increment and addition remain distinct when strings are legal', () => {
  const { root } = syntax('<let/x="2"/><Button onPress(){ x++; x = x + 1 }>${x}</Button>');
  assert.deepEqual(root.button.actions.map(a => a.value), [
    { increment: 'x' }, { add: [{ read: 'x' }, { number: 1 }] },
  ]);
  const styled = syntax('<View><Button class="px-2" onPress(){ x++ }>A</Button></View>');
  assert.equal(styled.root.view[0].button.class, 'px-2');
});

test('v4 also collects both fixed component protocols without inlining them in Node', () => {
  for (const [folder, kind] of [['05-static-forwarding', 'call'], ['06-static-state', 'instance']]) {
    const doc = collect(resolve(dir, `../${folder}/App.marko`), 4);
    assert.ok(doc.root.view.some(child => child[kind]));
    assert.ok(Object.keys(doc.modules).length);
  }
  // Dynamic positions keep the instance protocol since v4; Rust lowers row state.
  const dyn = normalize(parse('<View><if=show><my-card title="A"/></if></View>', `${dir}/Dyn.marko`), new Set(), 4);
  assert.deepEqual(dyn.root.view[0].if.body[0], { instance: { tag: 'my-card', title: 'A' } });
});

test('reject unsupported syntax instead of dropping flags, children or side effects', () => {
  for (const src of [
    '<if=show><Text>x</Text></if>', '<View><if(a,b)><Text>x</Text></if></View>',
    '<View><if(show) value=x><Text>x</Text></if></View>',
    '<View><for of=items><Text>x</Text></for></View>',
    '<View><for|x,y,z| of=items><Text>x</Text></for></View>',
    '<View><for|x| of=items by="id"><Text>x</Text></for></View>',
    '<View><if=show><level-one value=a/></if></View>',
    '<View class=name/>', '<Text>${a.slice(0)}</Text>', '<Text>${a.slice(0, 1, 2)}</Text>',
    '<Text>${a.slice(0, 1.5)}</Text>', '<Text>${a.map(fn)}</Text>', '<Text>${[1,,2]}</Text>',
    '<Text>${sum(a)}</Text>', '<Text>${sum(a, x => { return x })}</Text>',
    '<Text>${({ [k]: 1 })}</Text>', '<Text>${a.b()}</Text>',
    '<Button title="A" onPress(){}>B</Button>', '<Button title="A" onPress(){} extra=1/>',
    '<Button class=name onPress(){x++}>A</Button>', '<Button class="px-2" extra=1 onPress(){x++}>A</Button>',
    '<Button onPress(){ items.push(1) }>bad</Button>', '<Button onPress(){ x = fn() }>bad</Button>',
  ]) assert.throws(() => syntax(src), SyntaxError, src);
  for (const version of [1, 2, 3]) {
    for (const src of ['<let/a=[]/><View/>', '<View><if=show><Text>x</Text></if></View>', '<View class="x"/>']) {
      const nodes = parse(src, `${dir}/Old.marko`);
      assert.throws(() => normalize(nodes, version === 1 ? null : new Set(), version), SyntaxError);
    }
  }
});
