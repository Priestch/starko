import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const dir = import.meta.dirname;
const syntax5 = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 5);
const syntax4 = src => normalize(parse(src, `${dir}/Test.marko`), new Set(), 4);

test('v5 normalizes keyed <for by="id"> and arrow key functions', () => {
  const doc = collect(resolve(dir, 'KeyedCart.marko'), 5);
  assert.equal(doc.root.styled.host.view[2].for.by, 'id');

  const arrow = syntax5('<View><for|item| of=items by=(x => x.id)><Text>${item.name}</Text></for></View>');
  assert.deepEqual(arrow.root.view[0].for.by, ['x', { member: [{ local: 'x' }, 'id'] }]);

  const identity = syntax5('<View><for|item| of=items by=(x => x)><Text>${item}</Text></for></View>');
  assert.deepEqual(identity.root.view[0].for.by, ['x', { local: 'x' }]);
});

test('rejects invalid by attributes and v4 keyed for', () => {
  for (const src of [
    '<View><for|x| of=items by="a.b"><Text>${x}</Text></for></View>',
    '<View><for|x| of=items by=keyFn><Text>${x}</Text></for></View>',
    '<View><for|x| of=items by=(a, b => a)><Text>${x}</Text></for></View>',
    '<View><for|x| of=items by=(x => { return x.id })><Text>${x}</Text></for></View>',
  ]) {
    assert.throws(() => syntax5(src), SyntaxError, src);
  }
  assert.throws(
    () => syntax4('<View><for|x| of=items by="id"><Text>${x}</Text></for></View>'),
    SyntaxError,
  );
});
