import { resolve } from 'node:path';
import { syntax } from '../../official.mjs';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';

const dir = import.meta.dirname;
const check = process.argv.includes('--check');
for (const name of ['Lifecycle', 'Rows']) {
  buildEntry(resolve(dir, name), syntax(`${dir}/${name}.marko`), check);
}
