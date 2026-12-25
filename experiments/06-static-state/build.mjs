import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';
import { collect } from '../05-static-forwarding/build.mjs';

function build(name) {
  const base = resolve(import.meta.dirname, name);
  const syntax = collect(`${base}.marko`, 3);
  if (name !== 'Direct') {
    assert.deepEqual(Object.keys(syntax.modules), ['counter-card']);
    assert.equal(syntax.root.view.filter(child => child.instance).length, 2);
  }
  return buildEntry(base, syntax, process.argv.includes('--check'));
}

const app = build('App');
const direct = build('Direct');
assert.equal(app, direct, 'two static instances should compile like the handwritten expansion');
console.log(`App.js === Direct.js (${Buffer.byteLength(app)} bytes)`);
build('Shadow');
