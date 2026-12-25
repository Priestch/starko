import { join } from 'node:path';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';
import { normalize, readTemplate } from '../04-official-ast-nsh/frontend.mjs';

for (const name of ['Intersection', 'Retained']) {
  const base = join(import.meta.dirname, name);
  buildEntry(base, normalize(readTemplate(`${base}.marko`)), process.argv.includes('--check'));
}
