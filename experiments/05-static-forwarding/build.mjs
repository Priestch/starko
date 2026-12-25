import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { normalize, readTemplate } from '../04-official-ast-nsh/frontend.mjs';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';

// Keep module definitions separate from uses. Rust decides which calls can disappear.
export function collect(entry, version = 2) {
  const imports = new Set();
  function read(path) {
    try {
      return normalize(readTemplate(path), imports, version);
    } catch (error) {
      throw new Error(`${path}: ${error.message}`, { cause: error });
    }
  }
  const root = read(entry);
  const modules = {};
  // Set iteration visits newly discovered imports but never revisits a cycle.
  for (const name of imports) {
    const { declarations, root } = read(resolve(dirname(entry), 'tags', `${name}.marko`));
    modules[name] = { declarations, root };
  }
  return { ...root, modules };
}

if (import.meta.main) {
  function build(name, count) {
    const base = resolve(import.meta.dirname, name);
    const syntax = collect(`${base}.marko`);
    assert.equal(Object.keys(syntax.modules).length, count, `${name}: unexpected number of components`);
    return buildEntry(base, syntax, process.argv.includes('--check'));
  }
  const app = build('App', 5);
  const direct = build('Direct', 0);
  assert.equal(app, direct, 'forwarding left extra code in the generated entry');
  console.log(`App.js === Direct.js (${Buffer.byteLength(app)} bytes)`);
  build('Pair', 5);
}
