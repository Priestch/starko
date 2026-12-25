// Deliberately build from pristine Marko output, never from instrumented modules.
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { rolldown, VERSION } from 'rolldown';
import { compile, root } from './compile.mjs';

compile('optimized');
const outputDir = join(root, 'bundles');
mkdirSync(outputDir, { recursive: true });
console.log(`Rolldown ${VERSION}`);
for (const runtime of ['external', 'included']) {
  const build = await rolldown({
    cwd: root,
    input: './compiled/optimized/template.marko.mjs',
    platform: 'browser',
    treeshake: true,
    external: runtime === 'external' ? ['@marko/runtime-tags/dom'] : [],
    plugins: [{
      name: 'resolve-compiled-marko',
      resolveId(id, importer) {
        if (importer && id.endsWith('.marko')) return resolve(dirname(importer), id + '.mjs');
      },
    }],
  });
  try {
    for (const minify of [false, true]) {
      const { output } = await build.generate({ format: 'esm', minify });
      assert.equal(output.length, 1);
      const [chunk] = output;
      assert.equal(chunk.type, 'chunk');
      assert.equal(chunk.moduleIds.filter(id => id.endsWith('.marko.mjs')).length, 6);
      assert.equal(chunk.code.includes('recordForward'), false);
      const file = `${runtime}${minify ? '.min' : ''}.mjs`;
      writeFileSync(join(outputDir, file), chunk.code);
      console.log(`${file}: ${Buffer.byteLength(chunk.code)} bytes`);
      if (runtime === 'external') console.log(chunk.code);
    }
  } finally {
    await build.close();
  }
}
