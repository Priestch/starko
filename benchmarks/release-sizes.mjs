// Run from any directory. Build into a new temporary directory, never .nsh/out.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const cwd = resolve(import.meta.dirname, '..');
const out = mkdtempSync(join(tmpdir(), 'nsh-sizes-'));
const entries = {
  JS: 'App.tsx',
  Rust: 'RustCounter.js',
  App: 'experiments/06-static-state/App.js',
  Direct: 'experiments/06-static-state/Direct.js',
  Doubled: 'experiments/04-official-ast-nsh/App.js',
  Batch: 'experiments/04-official-ast-nsh/Batch.js',
  Chain: 'experiments/07-semantic-ir/Chain.js',
  Pruned: 'experiments/07-semantic-ir/Pruned.js',
  Arithmetic: 'experiments/07-semantic-ir/Direct.js',
  Intersection: 'experiments/08-update-plan/Intersection.js',
  Retained: 'experiments/08-update-plan/Retained.js',
  Cart: 'experiments/11-shopping-cart/Cart.js',
  SignalCart: 'experiments/12-comparison/SignalCart.tsx',
  HandCart: 'experiments/12-comparison/CartHand.js',
};
const bundles = new Map();
try {
  console.log(execFileSync('nsh', ['--version'], { cwd, encoding: 'utf8' }).trim());
  console.log('entry\tbundle.js (B)\tbundle.nshc (B)');
  for (const [label, entry] of Object.entries(entries)) {
    const dir = join(out, label);
    execFileSync('nsh', ['build', entry, '--release', '--out', dir], { cwd });
    const files = ['bundle.js', 'bundle.nshc'].map(file => readFileSync(join(dir, file)));
    console.log([label, ...files.map(file => file.length)].join('\t'));
    bundles.set(label, files);
  }
  assert.deepEqual(bundles.get('App'), bundles.get('Direct'), 'experiment 06 release output differs');
  for (const label of ['Chain', 'Pruned']) {
    assert.deepEqual(bundles.get(label), bundles.get('Arithmetic'), `${label} differs from direct arithmetic`);
  }
  console.log('App = Direct; Chain = Pruned = Arithmetic, byte for byte in both formats.');
} finally {
  rmSync(out, { recursive: true, force: true });
}
