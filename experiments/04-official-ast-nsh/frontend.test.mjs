import assert from 'node:assert/strict';
import test from 'node:test';
import { normalize, parse, readTemplate } from './frontend.mjs';

const dir = import.meta.dirname;

test('official AST: keep reads symbolic, desugar standalone increment, retain text spacing', () => {
  const nodes = readTemplate(`${dir}/App.marko`);
  assert.equal(nodes[1].attributes[0].value.type, 'BinaryExpression');
  const button = nodes[2].body.body.at(-1);
  const handler = button.attributes[0].value;
  assert.equal(handler.type, 'FunctionExpression');
  assert.equal(handler.body.body[0].expression.type, 'UpdateExpression');
  const { declarations, root } = normalize(nodes);
  assert.deepEqual(declarations[1], {
    kind: 'const', name: 'doubled', init: { mul: [{ read: 'count' }, { number: 2 }] },
  });
  assert.deepEqual(root.view[0].text, [{ literal: 'Count: ' }, { value: { read: 'count' } }]);
  assert.deepEqual(root.view[2].button, {
    title: '+1', actions: [{ target: 'count', value: { add: [{ read: 'count' }, { number: 1 }] } }],
  });
});

test('subtraction preserves operand order in the syntax IR', () => {
  const nodes = parse('<Text>${b - a}</Text>', `${dir}/subtract.marko`);
  assert.deepEqual(normalize(nodes).root.text, [{ value: { sub: [{ read: 'b' }, { read: 'a' }] } }]);
});

test('unsupported syntax never becomes raw JS or a silently ignored action', () => {
  for (const source of [
    '<Text>${b / a}</Text>',
    '<Text>${fn()}</Text>',
    '<View class="ignored"/>',
    '<Button onPress() { count.push(1) }>Bad</Button>',
    '<Button onPress() { obj.count++ }>Bad</Button>',
    '<Button onPress() { count++ }>${count}</Button>',
    '<View/><View/>',
  ]) {
    const nodes = parse(source, `${dir}/invalid.marko`);
    assert.throws(() => normalize(nodes), SyntaxError, source);
  }
});
