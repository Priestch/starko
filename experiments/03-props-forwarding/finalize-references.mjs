// Standalone source lesson. Reuse the locked Marko + jsdom versions from experiment 03.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { JSDOM } from 'jsdom';

// Keep the original binding identities across pruning. Only patch the translator in
// this process, not node_modules, the upstream checkout or the emitted modules.
const compilerURL = new URL('./compile.js', import.meta.resolve('@marko/runtime-tags/translator'));
const modules = new Map();
const hooks = registerHooks({
  resolve(id, ctx, next) {
    return modules.has(id) ? { url: id, shortCircuit: true } : next(id, ctx);
  },
  load(url, ctx, next) {
    if (modules.has(url)) return { format: 'module', source: modules.get(url), shortCircuit: true };
    if (url !== compilerURL.href) return next(url, ctx);
    let source = readFileSync(compilerURL, 'utf8');
    for (const [anchor, trace] of [
      ['const intersectionsBySection = finalizeReferences();', 'const beforePrune = [...allBindings];'],
      ['allocateIds(intersectionsBySection);', 'globalThis.reportBindings(beforePrune, intersectionsBySection);'],
    ]) {
      assert.equal(source.split(anchor).length, 2, `translator changed: ${anchor}`);
      source = source.replace(anchor, anchor.startsWith('const') ? `${trace}\n${anchor}` : `${anchor}\n${trace}`);
    }
    return { format: 'commonjs', source, shortCircuit: true };
  },
});
const { compileSync } = await import('@marko/compiler');
const translator = await import('@marko/runtime-tags/translator');
const optimize = process.argv.includes('--optimized');
const names = values => values ? [].concat(values).map(b => b.name).join('+') : '-';
globalThis.reportBindings = (bindings, intersections) => {
  for (const b of bindings) {
    if (!b.originalName || b.name === 'input') continue;
    const result = b.pruned ? 'pruned' : b === b.canonical ? `id=${b.id}` : `alias of ${b.canonical.name}`;
    console.log(`  ${b.name} uid=${b.uid} ${result} reads(expr)=${b.reads?.size ?? 0} state=${names(b.sources?.state)}`);
  }
  for (const [section, groups] of intersections) for (const group of groups) {
    const meta = section.intersections.get(group);
    console.log(`  ${names(group)}: ${meta.source ? 'source=' + meta.source.name : 'intersection id=' + meta.id}`);
  }
};

const math = '<const/a=count * 2/><const/b=a + 1/>';
const click = '<button onClick(){ count++ }>+1</button>';
function compile(label, body, button = click) {
  const source = '<let/count=0/>' + body + button;
  console.log(`\n${label}: ${source}`);
  const { code } = compileSync(source, `${import.meta.dirname}/${label}.marko`, {
    translator, output: 'dom', modules: 'esm', optimize, cache: new Map(),
  });
  console.log(code);
  return code;
}
const cases = {
  alias: '<const/a=count/><const/b=a/><const/c=b/><span>${c}</span>',
  unused: math + '<span>${count}</span>',
  impure: '<const/unused=console.log(count)/><span>${count}</span>',
  inline: math + '<span>${b}</span>',
  repeat: math + '<span>${b + b}</span>',
  shared: math + '<span>${b}</span><i>${b}</i>',
  common: math + '<span>${a + b}</span>',
  independent: '<let/other=0/><span>${count + other}</span><button onClick(){other++}>+</button>',
};
// Check the observed code shapes for this pinned translator, not a language guarantee.
const output = Object.fromEntries(Object.entries(cases).map(([name, body]) => [name, compile(name, body)]));
assert.match(output.alias, /const \$c = /);
assert.doesNotMatch(output.alias, /_const\(/);
assert.doesNotMatch(output.unused, /\* 2/);
assert.match(output.impure, /console\.log\(/);
assert.match(output.inline, /\* 2 \+ 1/);
assert.doesNotMatch(output.inline, /_const\(|const \$[ab] =/);
assert.match(output.repeat, /b \+ b/);
assert.match(output.shared, /\(\$scope, b\) =>/);
assert.equal(output.common.match(/_const\(/g)?.length, 2);
assert.doesNotMatch(output.common, /_or\(/);
assert.match(output.independent, /_or\(5,/);

// An event observes a difference that the final rendered arithmetic alone hides.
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
for (const [label, rhs, expected] of [
  ['directRead', 'count', ['0:0', '1:1', '2:2']],
  ['derivedRead', 'count + 0', ['0:0', '1:0', '2:1']],
]) {
  const code = compile(label, `<const/a=${rhs}/>` + '<let/seen=0/><span>${count}:${seen}</span>',
    '<button onClick(){ count++; seen = a }>+1</button>');
  const url = new URL(`./${label}.marko.mjs`, import.meta.url).href;
  modules.set(url, code);
  const app = (await import(url)).default.mount({}, document.body);
  const span = document.querySelector('span');
  const values = [span.textContent];
  for (let i = 0; i < 2; i++) {
    const done = new Promise(resolve => { afterFrame = resolve; });
    document.querySelector('button').click();
    await done;
    assert.equal(document.querySelector('span'), span);
    values.push(span.textContent);
  }
  assert.deepEqual(values, expected);
  console.log(`${rhs}: ${values.join(' → ')}`);
  app.destroy();
}
window.close();
hooks.deregister();
