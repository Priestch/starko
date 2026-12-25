import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { compile, syntax } from '../../official.mjs';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';

const dir = import.meta.dirname;
const check = process.argv.includes('--check');
const runtime = '../../nsh-marko-rt.js';
for (const name of ['Counter', 'ControlFlow']) {
  const entry = resolve(dir, `../../${name}.marko`);
  const js = buildEntry(resolve(dir, name), syntax(entry), check);
  const baseline = readFileSync(resolve(dir, `../../Rust${name}.js`), 'utf8');
  assert.equal(compile(entry, '--js'), baseline, `${name}: different JS from teaching frontend`);
  assert.equal(js, baseline.replace('./nsh-marko-rt.js', runtime));
  console.log(`${name}: identical JS with the same runtime path (${Buffer.byteLength(baseline)} B)`);
}
const mixed = resolve(dir, 'Mixed');
const js = buildEntry(mixed, syntax(`${mixed}.marko`), check);
assert.equal(compile(`${mixed}.marko`, '--js', runtime), js);

// Recompile every old native entry via v4 in memory, not with its original version selector.
let compared = 0;
for (const folder of readdirSync(resolve(dir, '..')).filter(name => /^0[4-8]-/.test(name))) {
  const root = resolve(dir, '..', folder);
  for (const file of readdirSync(root).filter(name => name.endsWith('.marko'))) {
    const entry = resolve(root, file);
    assert.equal(compile(entry, '--js', runtime), readFileSync(entry.replace(/\.marko$/, '.js'), 'utf8'), entry);
    compared++;
  }
}
assert.ok(compared >= 15);
console.log(`v4 matches ${compared} earlier official entries byte for byte`);
