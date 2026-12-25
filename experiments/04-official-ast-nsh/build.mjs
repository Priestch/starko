import { strict as assert } from 'node:assert';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { normalize, readTemplate } from './frontend.mjs';

const dir = import.meta.dirname;
const cwd = resolve(dir, '../..');
function output(path, data, check) {
  if (check) assert.equal(readFileSync(path, 'utf8'), data, `stale ${path}`);
  else writeFileSync(path, data);
}

// Both experiments emit entries two directories below the project root.
export function buildEntry(base, syntax, check) {
  const json = `${base}.syntax.json`;
  output(json, JSON.stringify(syntax, null, 2) + '\n', check);
  const js = execFileSync('cargo', [
    'run', '-q', '--locked', '--offline', '--', '--js', json, '../../nsh-marko-rt.js',
  ], { cwd, encoding: 'utf8' });
  assert.doesNotMatch(js, /\b(signal|memo|computed|effect|bindProp)\s*\(/);
  output(`${base}.js`, js, check);
  console.log(`${check ? 'checked' : 'generated'} ${base}.syntax.json and .js`);
  return js;
}

if (import.meta.main) {
  for (const name of ['App', 'Batch']) {
    const base = resolve(dir, name);
    buildEntry(base, normalize(readTemplate(`${base}.marko`)), process.argv.includes('--check'));
  }
}
