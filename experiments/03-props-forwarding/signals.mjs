// Source lesson 09. Observe a single Section before emission and a single click
// after mount. Hooks are local to this process and pinned to runtime-tags 6.6.0.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { JSDOM } from 'jsdom';

const optimize = process.argv.includes('--optimized');
const compiler = new URL('./compile.js', import.meta.resolve('@marko/runtime-tags/translator')).href;
const runtime = import.meta.resolve(optimize ? '@marko/runtime-tags/dom' : '@marko/runtime-tags/debug/dom');
const chunkPrefix = new URL('./dom-', runtime).href;
const modules = new Map();
const trace = { request: [], enqueue: [], run: [], text: [] };
const keys = new WeakMap();
globalThis.observeSignal = {
  plan(signals) {
    const list = v => v ? [].concat(v).map(s => s.identifier.name) : [];
    for (const s of signals.values()) {
      console.log(s.identifier.name, {
        values: s.values.map(v => v.signal.identifier.name),
        intersections: list(s.intersections), render: s.render.length, effect: s.effect.length,
      });
    }
  },
  request(id) { trace.request.push(id); },
  enqueue(render, id) { keys.set(render, id); trace.enqueue.push(id); },
  run(render) { trace.run.push(keys.get(render)); },
  text(node, value) { trace.text.push(`${node.parentNode.localName}=${value}`); },
};
function patch(source, anchor, replacement) {
  assert.equal(source.split(anchor).length, 2, `check pinned Marko hook: ${anchor}`);
  return source.replace(anchor, () => replacement);
}
const hooks = registerHooks({
  resolve(id, ctx, next) {
    return modules.has(id) ? { url: id, shortCircuit: true } : next(id, ctx);
  },
  load(url, ctx, next) {
    if (modules.has(url)) return { format: 'module', source: modules.get(url), shortCircuit: true };
    if (url === compiler) {
      const source = patch(readFileSync(new URL(url), 'utf8'), 'function writeSignals(section) {',
        'function writeSignals(section) { globalThis.observeSignal.plan(getSignals(section));');
      return { format: 'commonjs', source, shortCircuit: true };
    }
    if (url.startsWith(chunkPrefix) && url.endsWith('.mjs')) {
      let source = readFileSync(new URL(url), 'utf8');
      const start = source.match(/function queueRender\(scope, signal, signalKey, [^\n]+\{/)[0];
      source = patch(source, start, start + 'globalThis.observeSignal.request(signalKey);');
      source = patch(source, 'queuePendingRender(render);',
        'globalThis.observeSignal.enqueue(render, signalKey); queuePendingRender(render);');
      source = patch(source, 'runRender(render);', 'globalThis.observeSignal.run(render); runRender(render);');
      source = patch(source, 'function _text(node, value) {',
        'function _text(node, value) { globalThis.observeSignal.text(node, value);');
      return { format: 'module', source, shortCircuit: true };
    }
    return next(url, ctx);
  },
});
const { compileSync } = await import('@marko/compiler');
const translator = await import('@marko/runtime-tags/translator');
const { window } = new JSDOM('<!doctype html><body></body>', { pretendToBeVisual: true });
for (const key of ['window', 'document', 'Text', 'Node', 'Element', 'HTMLElement', 'DocumentFragment']) {
  globalThis[key] = window[key];
}
globalThis.requestAnimationFrame = window.requestAnimationFrame.bind(window);
let afterFrame;
globalThis.MessageChannel = class {
  port1 = {};
  port2 = { postMessage: () => setImmediate(() => { this.port1.onmessage(); afterFrame(); }) };
};

for (const [label, action, sum, diff, writes] of [
  ['bothChange', 'b++; a++; a++', 14, 8, [4, 3, 3]],
  ['sameDiff', 'b++; a++', 13, 9, [4, 3]],
  // Keep b independently writable at compile time, but skip its write on this click.
  ['onlyA', 'if (a > 1) b++; a++', 12, 8, [3]],
]) {
  const source = '<let/a=1/><let/b=10/><const/sum=a+b/><span>${sum}</span><i>${b - a}</i>' +
    `<button onClick(){ ${action} }>go</button>`;
  console.log('\n' + source);
  const { code } = compileSync(source, `${import.meta.dirname}/${label}.marko`, {
    translator, output: 'dom', modules: 'esm', optimize, cache: new Map(),
  });
  console.log(code);
  assert.equal(code.match(/_or\(5,/g)?.length, 1);
  assert.doesNotMatch(code, /const \$sum =/);
  const url = new URL(`./${label}.marko.mjs`, import.meta.url).href;
  modules.set(url, code);
  for (const items of Object.values(trace)) items.length = 0;
  const app = (await import(url)).default.mount({}, document.body);
  assert.deepEqual(trace.text, ['i=9', 'span=11']);
  assert.deepEqual(trace.request, []);
  const nodes = ['span', 'i'].map(tag => document.querySelector(tag).firstChild);
  const values = () => nodes.map(node => node.data);
  assert.deepEqual(values(), ['11', '9']);
  for (const items of Object.values(trace)) items.length = 0;
  const mutations = [];
  const observer = new window.MutationObserver(batch => mutations.push(...batch));
  observer.observe(document.body, { subtree: true, characterData: true, childList: true });
  const done = new Promise(resolve => { afterFrame = resolve; });
  document.querySelector('button').click();
  assert.deepEqual(values(), ['11', '9']);
  await done;
  mutations.push(...observer.takeRecords());
  observer.disconnect();
  console.log({ ...trace, mutations: mutations.map(m => m.target.parentNode.localName), values: values() });
  const sources = [...new Set(writes)];
  assert.deepEqual(trace.request, [...writes, ...sources.map(() => 5)]);
  assert.deepEqual(trace.enqueue, [...sources, 5]);
  assert.deepEqual(trace.run, [...sources, 5].sort((a, b) => a - b));
  const changes = diff === 9 ? 1 : 2;
  assert.deepEqual(trace.text, [`i=${diff}`, `span=${sum}`]);
  assert.deepEqual(values(), [String(sum), String(diff)]);
  assert.deepEqual(mutations.map(m => m.type), Array(changes).fill('characterData'));
  assert.deepEqual(mutations.map(m => nodes.indexOf(m.target)), changes === 2 ? [1, 0] : [0]);
  app.destroy();
}
window.close();
hooks.deregister();
