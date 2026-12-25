// Test raw modules by default; --bundles measures previously generated files.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { Session } from 'node:inspector/promises';
import { basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';
import { compile, levels } from './compile.mjs';

// Each runtime installs delegated events on document. Never load both on the
// same document: a single click can otherwise reach both runtime listeners.
function createWindow() {
  const { window } = new JSDOM('<!doctype html><body></body>', { pretendToBeVisual: true });
  for (const k of ['window', 'document', 'Text', 'Node', 'Element', 'HTMLElement', 'DocumentFragment']) {
    globalThis[k] = window[k];
  }
  globalThis.requestAnimationFrame = window.requestAnimationFrame.bind(window);
  return window;
}
// Like Marko's jsdom fixture, emulate the browser's trailing MessageChannel task.
// Wait for it before mounting the next case so scheduler state is not shared.
let afterFrame;
globalThis.MessageChannel = class {
  port1 = {};
  port2 = { postMessage: () => setImmediate(() => {
    this.port1.onmessage();
    afterFrame();
  }) };
};

const calls = [];
globalThis.recordForward = (name, scope, value) => calls.push({ name, scope, value });
const base = new URL('./compiled/', import.meta.url).href;
const hooks = registerHooks({
  resolve(specifier, ctx, next) {
    if (ctx.parentURL?.startsWith(base) && specifier.endsWith('.marko')) {
      const traced = ctx.parentURL.endsWith('?trace');
      return next(specifier + '.mjs' + (traced ? '?trace' : ''), ctx);
    }
    return next(specifier, ctx);
  },
  load(url, ctx, next) {
    if (!url.startsWith(base) || !url.endsWith('?trace')) return next(url, ctx);
    const file = fileURLToPath(url);
    const layer = basename(file, '.marko.mjs');
    let source = readFileSync(file, 'utf8');
    // Only instrument in memory. Preserve the function's parameters and return value.
    if (layer !== 'template') {
      for (const [fn, arg] of [['$input_value', 'input_value'], ['$input', 'input']]) {
        const start = `export const ${fn} = ($scope, ${arg}) => `;
        assert.equal(source.split(start).length, 2, `check ${layer}.${fn} before tracing`);
        source = source.replace(start, () => `${start}void globalThis.recordForward('${layer}.${fn}', $scope, ${arg}) || `);
      }
    }
    return { format: 'module', shortCircuit: true, source };
  },
});

// Match function bodies by source offsets, not minified names. The five
// generated arrows each pass (scope.a, value) to the next writer or _text.
async function checkCoverage(session, url) {
  const { result } = await session.post('Profiler.takePreciseCoverage');
  const script = result.find(s => s.url === url.href);
  assert.ok(script, `no V8 coverage for ${url}`);
  const source = readFileSync(url, 'utf8');
  const writers = [];
  for (const { functionName, ranges: [range] } of script.functions) {
    const body = source.slice(range.startOffset, range.endOffset).replace(/\s/g, '');
    if (/^\(([$\w]+),([$\w]+)\)=>[$\w]+\(\1\.a,\2\)$/.test(body)) {
      writers.push({ name: functionName, count: range.count });
    }
  }
  console.log(`${basename(url.pathname)} click (source order):`, writers.map(w => `${w.name}=${w.count}`).join(', '));
  assert.deepEqual(writers.map(w => w.count), [1, 1, 1, 1, 1]);
}

async function exercise(mode, traced, session) {
  const url = new URL(session ? `./bundles/${mode}.mjs` : `./compiled/${mode}/template.marko.mjs`, import.meta.url);
  if (traced) url.search = 'trace';
  const module = await import(url.href);
  calls.length = 0;
  const app = module.default.mount({}, document.body);
  const button = document.querySelector('button');
  const output = document.querySelector('output');
  const text = output.firstChild;
  assert.equal(text.data, '0');
  assert.equal(document.body.querySelectorAll('*').length, 2);
  const expected = levels.map(layer => `${layer}.$input_value`);
  const scopes = calls.map(c => c.scope);
  if (traced) {
    assert.deepEqual(calls.map(c => c.name), expected);
    assert.equal(new Set(scopes).size, 5);
  }
  calls.length = 0;
  const records = [];
  const observer = new window.MutationObserver(batch => records.push(...batch));
  observer.observe(document.body, { subtree: true, characterData: true, characterDataOldValue: true, childList: true, attributes: true });
  if (session) await session.post('Profiler.takePreciseCoverage'); // discard mount counts
  const done = new Promise(resolve => { afterFrame = resolve; });
  button.click();
  const timeout = setTimeout(() => { throw new Error('Marko did not flush'); }, 3000);
  await done;
  clearTimeout(timeout);
  records.push(...observer.takeRecords());
  observer.disconnect();
  assert.equal(records.length, 1);
  assert.equal(records[0].type, 'characterData');
  assert.equal(records[0].target, text);
  assert.equal(records[0].oldValue, '0');
  assert.equal(output.firstChild, text);
  assert.equal(text.data, '1');
  assert.equal(document.querySelector('button'), button);
  if (traced) {
    assert.deepEqual(calls.map(c => c.name), expected);
    calls.forEach(({ scope, value }, i) => {
      assert.equal(value, 1);
      assert.equal(scope, scopes[i]);
    });
    console.log(`${mode} click: ${calls.map(c => c.name).join(' -> ')}`);
    console.log(`${mode}: 5 distinct reused child scopes, 0 full $input calls, walks=${JSON.stringify(module.$walks)}`);
  }
  console.log(`${mode} ${traced ? 'traced' : 'plain'}: 1 characterData mutation, same text node, ${document.body.innerHTML}`);
  if (session) await checkCoverage(session, url);
  app.destroy();
  assert.equal(document.body.childNodes.length, 0);
}

async function testBundles() {
  const session = new Session();
  session.connect();
  try {
    await session.post('Profiler.enable');
    await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
    // Both external bundles import the same runtime, so use the same document.
    for (const group of [['external', 'external.min'], ['included'], ['included.min']]) {
      const browser = createWindow();
      try {
        for (const mode of group) await exercise(mode, false, session);
      } finally {
        browser.close();
      }
    }
  } finally {
    session.disconnect();
  }
}

try {
  if (process.argv.includes('--bundles')) {
    await testBundles();
  } else {
    for (const mode of ['debug', 'optimized']) {
      compile(mode);
      const browser = createWindow();
      try {
        await exercise(mode, false);
        await exercise(mode, true);
      } finally {
        browser.close();
      }
    }
  }
} finally {
  hooks.deregister();
}
