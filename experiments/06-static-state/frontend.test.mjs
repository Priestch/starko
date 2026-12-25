import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import test from 'node:test';
import { normalize, parse } from '../04-official-ast-nsh/frontend.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

const file = resolve(import.meta.dirname, 'App.marko');

test('one local declaration, two static call sites, no pre-expanded state', () => {
  const doc = collect(file, 3);
  assert.deepEqual(doc.declarations, []);
  assert.deepEqual(doc.root.view, ['A', 'B'].map(title => ({ instance: { tag: 'counter-card', title } })));
  const card = doc.modules['counter-card'];
  assert.deepEqual(card.declarations, [{ kind: 'let', name: 'count', init: { number: 0 } }]);
  assert.deepEqual(card.root.view[1].button.title, [{ input: 'title' }, { literal: '+1' }]);
  assert.equal(card.root.view[1].button.actions[0].target, 'count');
});

test('only fixed call sites with one static title are allowed', () => {
  for (const source of [
    '<counter-card title=name/>',
    '<counter-card title="A" extra=1/>',
    '<counter-card title="A">Child</counter-card>',
    '<if=active><counter-card title="A"/></if>',
    '<for|x| of=items><counter-card title="A"/></for>',
  ]) {
    const nodes = parse(source, file);
    assert.throws(() => normalize(nodes, new Set(), 3), SyntaxError, source);
  }
});
