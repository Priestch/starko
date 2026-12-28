import { resolve } from 'node:path';
import { syntax } from '../../official.mjs';
import { buildEntry } from '../04-official-ast-nsh/build.mjs';

const dir = import.meta.dirname;
const check = process.argv.includes('--check');
buildEntry(resolve(dir, 'Scale200'), syntax(`${dir}/Scale200.marko`, 5), check);
