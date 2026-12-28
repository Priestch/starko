// Multi-run (5x) wall-clock microsecond & GC benchmark via `nsh test --release --trace`.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const dir = import.meta.dirname;
const runs = 5;
const steps = [
  'await app.press("+ >> nth=0");',
  'await app.press("EditMid");',
  'await app.press("Tax+1");',
  'await app.press("SwapEnds");',
  'await app.press("Prepend");',
  'await app.press("Filter");',
  'await app.press("Filter");',
  'await app.press("Clear");',
  'await app.press("Rebuild");',
].join('\n') + '\n';

const labels = [
  '+ row0',
  'EditMid',
  'Tax+1',
  'SwapEnds',
  'Prepend',
  'Filter on',
  'Filter off',
  'Clear',
  'Rebuild',
];

function parseTrace(output) {
  const ff = output.match(/perf first frame: eval (\d+)µs, total (\d+)µs/);
  const gc = output.match(/perf gc: (\d+)µs/);
  assert.ok(ff, 'missing perf first frame');
  const commits = [...output.matchAll(/perf commit: (\d+) ops, (\d+)µs/g)].map(m => ({
    ops: Number(m[1]),
    us: Number(m[2]),
  }));
  const turns = [...output.matchAll(/perf turn: (\d+)µs/g)].map(m => Number(m[1]));
  assert.equal(commits.length, 1 + labels.length, `expected ${1 + labels.length} commits`);
  assert.equal(turns.length, labels.length);
  return {
    evalUs: Number(ff[1]),
    totalUs: Number(ff[2]),
    gcUs: gc ? Number(gc[1]) : 0,
    mountCommitUs: commits[0].us,
    steps: labels.map((label, i) => ({
      label,
      commitUs: commits[i + 1].us,
      turnUs: turns[i],
    })),
  };
}

function stats(arr) {
  const sorted = [...arr].sort((a, b) => a - b);
  const med = sorted[Math.floor(sorted.length / 2)];
  return `${med} (${sorted[0]}–${sorted.at(-1)})`;
}

function measure(entry) {
  const samples = [];
  for (let r = 0; r < runs; r++) {
    const res = spawnSync('nsh', ['test', join(dir, entry), '--release', '--trace'], {
      input: steps,
      encoding: 'utf8',
      stdio: ['pipe', 'pipe', 'pipe'],
      maxBuffer: 32 * 1024 * 1024,
    });
    if (res.status !== 0) {
      throw new Error(res.stderr || `nsh exited with ${res.status}`);
    }
    samples.push(parseTrace(`${res.stdout}\n${res.stderr}`));
  }
  const tmp = mkdtempSync(join(tmpdir(), 'nsh-16-'));
  let sizes;
  try {
    execFileSync('nsh', ['build', join(dir, entry), '--release', '--out', tmp], { encoding: 'utf8' });
    sizes = {
      js: readFileSync(join(tmp, 'bundle.js')).length,
      nshc: readFileSync(join(tmp, 'bundle.nshc')).length,
    };
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  return { samples, sizes };
}

const sig = measure('Signal200.tsx');
const cmp = measure('Scale200.js');

console.log(`Bundle: Signal200=${sig.sizes.js}/${sig.sizes.nshc} B, Scale200=${cmp.sizes.js}/${cmp.sizes.nshc} B`);
console.log('Phase (5 runs median, min–max µs)\tSignal200\tScale200');
for (const [label, get] of [
  ['first frame eval', s => s.evalUs],
  ['first frame total', s => s.totalUs],
  ['mount commit', s => s.mountCommitUs],
  ['gc', s => s.gcUs],
]) {
  console.log(`${label}\t${stats(sig.samples.map(get))}\t${stats(cmp.samples.map(get))}`);
}
for (let i = 0; i < labels.length; i++) {
  const sCm = stats(sig.samples.map(s => s.steps[i].commitUs));
  const cCm = stats(cmp.samples.map(s => s.steps[i].commitUs));
  const sTn = stats(sig.samples.map(s => s.steps[i].turnUs));
  const cTn = stats(cmp.samples.map(s => s.steps[i].turnUs));
  console.log(`${labels[i]} (commit / turn)\t${sCm} / ${sTn}\t${cCm} / ${cTn}`);
}
