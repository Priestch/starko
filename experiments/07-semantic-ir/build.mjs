import assert from 'node:assert/strict';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';
import { join } from 'node:path';
import { normalize, readTemplate } from '../04-official-ast-nsh/frontend.mjs';

function compile(name) {
  const base = join(import.meta.dirname, name);
  const syntax = normalize(readTemplate(`${base}.marko`));
  return buildEntry(base, syntax, process.argv.includes('--check'));
}

const direct = compile('Direct');
assert.equal(compile('Chain'), direct);
assert.equal(compile('Pruned'), direct);
console.log(`Chain.js === Pruned.js === Direct.js (${Buffer.byteLength(direct)} bytes)`);
compile('Timing');
compile('Shared');
