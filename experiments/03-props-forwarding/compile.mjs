import { compileFileSync, version } from '@marko/compiler';
import * as translator from '@marko/runtime-tags/translator';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const root = import.meta.dirname;
export const levels = ['level-one', 'level-two', 'level-three', 'level-four', 'leaf-value'];
export const files = ['template', ...levels.map(name => `tags/${name}`)];

export function compile(mode) {
  const cache = new Map();
  for (const file of files) {
    const { code } = compileFileSync(join(root, `${file}.marko`), {
      translator, cache, output: 'dom', modules: 'esm', optimize: mode === 'optimized',
    });
    // Keep the exact compiler output, including .marko import specifiers.
    const out = join(root, 'compiled', mode, `${file}.marko.mjs`);
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, code + '\n');
  }
  console.log(`@marko/compiler ${version} | ${mode}: ${files.length} DOM modules`);
}

if (import.meta.main) {
  for (const mode of ['debug', 'optimized']) compile(mode);
}
