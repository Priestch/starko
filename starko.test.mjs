import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import {
  cpSync,
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const root = import.meta.dirname;
const cli = join(root, 'starko.mjs');

function runCli(args) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: root,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

async function waitFor(fn, timeoutMs = 8000, stepMs = 40) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (fn()) return;
    await new Promise(r => setTimeout(r, stepMs));
  }
  throw new Error(`timed out after ${timeoutMs}ms`);
}

test('check verifies committed v5 experiments and skips tags/', () => {
  const res = runCli([
    'check',
    'experiments/14-components',
    'experiments/15-keyed-list',
    'experiments/16-scale-benchmark',
    '--emit-syntax',
  ]);
  assert.equal(res.status, 0, res.stderr || res.stdout);
  assert.match(res.stdout, /checked experiments\/14-components\/Cart\.js/);
  assert.match(res.stdout, /checked experiments\/15-keyed-list\/KeyedCart\.js/);
  assert.match(res.stdout, /checked experiments\/16-scale-benchmark\/Scale200\.js/);
});

test('single-file build, -o, --emit-syntax, and --check failure detection', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'starko-single-'));
  try {
    const outJs = join(tmp, 'nested', 'Scale200.js');
    const outJson = join(tmp, 'nested', 'Scale200.syntax.json');
    const build = runCli([
      'build',
      'experiments/16-scale-benchmark/Scale200.marko',
      '-o',
      outJs,
      '--emit-syntax',
    ]);
    assert.equal(build.status, 0, build.stderr);
    assert.ok(existsSync(outJs));
    assert.ok(existsSync(outJson));

    const okCheck = runCli([
      'check',
      'experiments/16-scale-benchmark/Scale200.marko',
      '-o',
      outJs,
      '--emit-syntax',
    ]);
    assert.equal(okCheck.status, 0, okCheck.stderr);

    writeFileSync(outJs, readFileSync(outJs, 'utf8') + '\n// mutated\n');
    const badCheck = runCli([
      'check',
      'experiments/16-scale-benchmark/Scale200.marko',
      '-o',
      outJs,
      '--emit-syntax',
    ]);
    assert.notEqual(badCheck.status, 0);
    assert.match(badCheck.stderr, /stale/);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test('directory build --out-dir skips tags/ and builds all entries', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'starko-dir-'));
  try {
    const src = join(tmp, 'src');
    const out = join(tmp, 'out');
    cpSync(join(root, 'experiments/14-components/Cart.marko'), join(src, 'Cart.marko'));
    cpSync(join(root, 'experiments/14-components/tags'), join(src, 'tags'), { recursive: true });
    cpSync(join(root, 'Counter.marko'), join(src, 'Counter.marko'));

    const res = runCli(['build', src, '--out-dir', out]);
    assert.equal(res.status, 0, res.stderr);
    assert.ok(existsSync(join(out, 'Cart.js')));
    assert.ok(existsSync(join(out, 'Counter.js')));
    assert.ok(!existsSync(join(out, 'tags')), 'tags/ should not be emitted as standalone entries');
    const js = readFileSync(join(out, 'Cart.js'), 'utf8');
    assert.match(js, /from ['"].*nsh-marko-rt\.js['"];/);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test('inspect plan and js match official.mjs output', () => {
  for (const mode of ['plan', 'js']) {
    const a = runCli(['inspect', mode, 'Counter.marko']);
    assert.equal(a.status, 0, a.stderr);
    const b = execFileSync(process.execPath, [join(root, 'official.mjs'), `--${mode}`, 'Counter.marko'], {
      cwd: root,
      encoding: 'utf8',
    });
    assert.equal(a.stdout, b);
  }
});

test('build --watch recompiles on entry and tags/ edits and exits cleanly', async () => {
  const tmp = mkdtempSync(join(tmpdir(), 'starko-watch-'));
  let child;
  try {
    cpSync(join(root, 'experiments/10-dynamic-components/Lifecycle.marko'), join(tmp, 'Lifecycle.marko'));
    cpSync(join(root, 'experiments/10-dynamic-components/tags'), join(tmp, 'tags'), { recursive: true });

    const outJs = join(tmp, 'Lifecycle.js');
    let output = '';
    child = spawn(process.execPath, [cli, 'build', join(tmp, 'Lifecycle.marko'), '--watch'], {
      cwd: root,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    child.stdout.on('data', chunk => { output += chunk.toString(); });
    child.stderr.on('data', chunk => { output += chunk.toString(); });

    await waitFor(() => existsSync(outJs) && output.includes('[watch] watching'));

    // 1. Edit entry template
    const entryPath = join(tmp, 'Lifecycle.marko');
    const entrySrc = readFileSync(entryPath, 'utf8').replace('Toggle', 'Switch');
    writeFileSync(entryPath, entrySrc);
    await waitFor(() => readFileSync(outJs, 'utf8').includes('"Switch"'));

    // 2. Edit tag component template
    const tagPath = join(tmp, 'tags/counter-card.marko');
    const tagSrc = readFileSync(tagPath, 'utf8').replace('+1</Button>', '+One</Button>');
    writeFileSync(tagPath, tagSrc);
    await waitFor(() => readFileSync(outJs, 'utf8').includes('+One"'));

    const exited = new Promise(resolveExit => child.once('exit', code => resolveExit(code)));
    child.kill('SIGTERM');
    const code = await exited;
    assert.equal(code, 0);
  } finally {
    if (child && child.exitCode === null) child.kill('SIGKILL');
    rmSync(tmp, { recursive: true, force: true });
  }
});

test('bundle builds nsh release bundle.js and bundle.nshc', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'starko-bundle-'));
  try {
    cpSync(join(root, 'experiments/14-components/Cart.marko'), join(tmp, 'Cart.marko'));
    cpSync(join(root, 'experiments/14-components/tags'), join(tmp, 'tags'), { recursive: true });
    const dist = join(tmp, 'dist');
    const res = runCli(['bundle', join(tmp, 'Cart.marko'), '--', '--release', '--out', dist]);
    assert.equal(res.status, 0, res.stderr || res.stdout);
    assert.ok(statSync(join(dist, 'bundle.js')).size > 0);
    assert.ok(statSync(join(dist, 'bundle.nshc')).size > 0);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test('--version and -V report package version', () => {
  for (const flag of ['--version', '-V']) {
    const res = runCli([flag]);
    assert.equal(res.status, 0, res.stderr);
    assert.equal(res.stdout.trim(), 'starko 0.1.0');
  }
});

test('CLI rejects invalid arguments and syntax errors', () => {
  assert.notEqual(runCli(['unknown-cmd']).status, 0);
  assert.notEqual(runCli(['build', 'Counter.marko', 'ControlFlow.marko', '-o', 'out.js']).status, 0);
  assert.notEqual(runCli(['build', 'Counter.marko', '--watch', '--check']).status, 0);

  const tmp = mkdtempSync(join(tmpdir(), 'starko-err-'));
  try {
    const bad = join(tmp, 'Bad.marko');
    writeFileSync(bad, '<View><Text>${missingVar}</Text></View>\n');
    const res = runCli(['build', bad]);
    assert.notEqual(res.status, 0);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});
