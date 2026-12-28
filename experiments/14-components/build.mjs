import { resolve } from 'node:path';
import { syntax } from '../../official.mjs';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';

const dir = import.meta.dirname;
const check = process.argv.includes('--check');
buildEntry(resolve(dir, 'Cart'), syntax(`${dir}/Cart.marko`, 5), check);
