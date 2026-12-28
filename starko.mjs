#!/usr/bin/env node
// Unified Starko CLI: Marko Source AST frontend + cached native Rust backend.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
  watch,
  writeFileSync,
} from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { normalize, readTemplate } from './experiments/04-official-ast-nsh/frontend.mjs';

const repoRoot = import.meta.dirname;
const runtimeFile = join(repoRoot, 'nsh-marko-rt.js');
const validModes = new Set(['--syntax', '--ast', '--semantic', '--ir', '--plan', '--js']);
const skipDirs = new Set(['node_modules', '.git', '.nsh', 'target', 'tags']);
let cachedBin = null;

function maxRustMtime(dir) {
  let latest = 0;
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) latest = Math.max(latest, maxRustMtime(full));
    else if (name.endsWith('.rs') && st.mtimeMs > latest) latest = st.mtimeMs;
  }
  return latest;
}

export function ensureCompiler() {
  if (process.env.STARKO_BIN) return process.env.STARKO_BIN;
  if (cachedBin) return cachedBin;
  const exe = process.platform === 'win32' ? 'starko.exe' : 'starko';
  const bin = join(repoRoot, 'target', 'debug', exe);
  let sourceMtime = maxRustMtime(join(repoRoot, 'src'));
  for (const manifest of ['Cargo.toml', 'Cargo.lock']) {
    const full = join(repoRoot, manifest);
    if (existsSync(full)) sourceMtime = Math.max(sourceMtime, statSync(full).mtimeMs);
  }
  const stale = !existsSync(bin) || statSync(bin).mtimeMs < sourceMtime;
  if (stale) {
    try {
      execFileSync('cargo', ['build', '-q', '--locked', '--offline'], {
        cwd: repoRoot,
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'pipe'],
      });
    } catch (error) {
      const msg = error.stderr ? error.stderr.trim() : error.message;
      throw new Error(`failed to build starko compiler: ${msg}`, { cause: error });
    }
  }
  cachedBin = bin;
  return bin;
}

export function collectWithDeps(entry, version = 5) {
  const absEntry = resolve(entry);
  const imports = new Set();
  const deps = [absEntry];
  function read(path) {
    try {
      return normalize(readTemplate(path), imports, version);
    } catch (error) {
      throw new Error(`${path}: ${error.message}`, { cause: error });
    }
  }
  const root = read(absEntry);
  const modules = {};
  for (const name of imports) {
    const tagPath = resolve(dirname(absEntry), 'tags', `${name}.marko`);
    deps.push(tagPath);
    const mod = read(tagPath);
    modules[name] = { declarations: mod.declarations, root: mod.root };
  }
  return { syntax: { ...root, modules }, deps };
}

export function syntax(entry, version = 5) {
  return collectWithDeps(entry, version).syntax;
}

export function runCompiler(mode, syntaxObj, runtime) {
  const bin = ensureCompiler();
  const input = JSON.stringify(syntaxObj, null, 2) + '\n';
  const args = [mode, '-', ...(runtime ? [runtime] : [])];
  try {
    return execFileSync(bin, args, {
      cwd: repoRoot,
      input,
      encoding: 'utf8',
      stdio: ['pipe', 'pipe', 'pipe'],
    });
  } catch (error) {
    const msg = error.stderr ? error.stderr.trim() : error.message;
    throw new Error(msg, { cause: error });
  }
}

export function compile(entry, mode, runtime, version = 5) {
  if (!validModes.has(mode)) {
    throw new Error(`invalid inspect mode: ${mode}`);
  }
  const syntaxObj = syntax(entry, version);
  if (mode === '--syntax') return JSON.stringify(syntaxObj, null, 2) + '\n';
  return runCompiler(mode, syntaxObj, runtime);
}

export function resolveRuntimePath(outJsPath, explicitRuntime) {
  if (explicitRuntime) return explicitRuntime;
  let rel = relative(dirname(resolve(outJsPath)), runtimeFile).replace(/\\/g, '/');
  if (!rel.startsWith('.') && !rel.startsWith('/')) rel = `./${rel}`;
  return rel;
}

export function discoverEntries(targetPath) {
  const abs = resolve(targetPath);
  const st = statSync(abs);
  if (st.isFile()) {
    if (!abs.endsWith('.marko')) {
      throw new Error(`expected a .marko file: ${targetPath}`);
    }
    return [{ entry: abs, baseDir: dirname(abs) }];
  }
  if (!st.isDirectory()) {
    throw new Error(`not a file or directory: ${targetPath}`);
  }
  const found = [];
  function walk(dir) {
    for (const name of readdirSync(dir).sort()) {
      const full = join(dir, name);
      const item = statSync(full);
      if (item.isDirectory()) {
        if (!skipDirs.has(name)) walk(full);
      } else if (name.endsWith('.marko')) {
        found.push({ entry: full, baseDir: abs });
      }
    }
  }
  walk(abs);
  if (!found.length) {
    throw new Error(`no .marko entry files found in ${targetPath}`);
  }
  return found;
}

export function buildEntryFile({
  entry,
  outJs,
  runtime,
  version = 5,
  emitSyntax = false,
  check = false,
}) {
  const t0 = performance.now();
  const absEntry = resolve(entry);
  const absOutJs = resolve(outJs);
  const runtimePath = resolveRuntimePath(absOutJs, runtime);
  const { syntax: syntaxObj, deps } = collectWithDeps(absEntry, version);
  const js = runCompiler('--js', syntaxObj, runtimePath);
  assert.doesNotMatch(js, /\b(signal|memo|computed|effect|bindProp)\s*\(/);
  const outSyntax = emitSyntax
    ? absOutJs.endsWith('.js')
      ? absOutJs.replace(/\.js$/, '.syntax.json')
      : `${absOutJs}.syntax.json`
    : null;
  const syntaxStr = emitSyntax ? JSON.stringify(syntaxObj, null, 2) + '\n' : null;
  if (check) {
    if (!existsSync(absOutJs) || readFileSync(absOutJs, 'utf8') !== js) {
      throw new Error(`stale ${absOutJs}`);
    }
    if (emitSyntax && (!existsSync(outSyntax) || readFileSync(outSyntax, 'utf8') !== syntaxStr)) {
      throw new Error(`stale ${outSyntax}`);
    }
  } else {
    mkdirSync(dirname(absOutJs), { recursive: true });
    writeFileSync(absOutJs, js);
    if (emitSyntax) writeFileSync(outSyntax, syntaxStr);
  }
  const ms = Math.round(performance.now() - t0);
  return { entry: absEntry, outJs: absOutJs, outSyntax, deps, bytes: Buffer.byteLength(js), ms };
}

function usage() {
  return [
    'usage:',
    '  starko build <path...> [-o|--out <file>] [--out-dir <dir>] [--runtime <path>] [--version <4|5>] [--emit-syntax] [--check] [-w|--watch]',
    '  starko check <path...> [--out <file>] [--out-dir <dir>] [--runtime <path>] [--version <4|5>] [--emit-syntax]',
    '  starko inspect <syntax|ast|semantic|ir|plan|js> <file.marko> [--runtime <path>] [--version <4|5>]',
    '  starko dev <file.marko> [-o|--out <file>] [--runtime <path>] [--version <4|5>] [-- ...nshArgs]',
    '  starko bundle <file.marko> [--js-out <file>] [--runtime <path>] [--version <4|5>] [-- ...nshArgs]',
    '  starko -V | --version | -h | --help',
  ].join('\n');
}

function parseVersion(val) {
  const v = Number(val);
  if (v !== 4 && v !== 5) throw new Error(`invalid --version: ${val} (expected 4 or 5)`);
  return v;
}

function parseBuildArgs(args, defaultCheck) {
  const opts = {
    targets: [],
    out: null,
    outDir: null,
    runtime: null,
    version: 5,
    emitSyntax: false,
    check: defaultCheck,
    watch: false,
  };
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '-o' || a === '--out') opts.out = args[++i];
    else if (a === '--out-dir') opts.outDir = args[++i];
    else if (a === '--runtime') opts.runtime = args[++i];
    else if (a === '--version') opts.version = parseVersion(args[++i]);
    else if (a === '--emit-syntax') opts.emitSyntax = true;
    else if (a === '--check') opts.check = true;
    else if (a === '-w' || a === '--watch') opts.watch = true;
    else if (a.startsWith('-')) throw new Error(`unknown option: ${a}`);
    else opts.targets.push(a);
  }
  if (!opts.targets.length) throw new Error('missing <path...> target');
  if (opts.out && opts.outDir) throw new Error('cannot combine --out and --out-dir');
  if (opts.watch && opts.check) throw new Error('cannot combine --watch and --check');
  return opts;
}

function resolveOutJs(item, opts) {
  if (opts.out) return resolve(opts.out);
  if (opts.outDir) {
    const rel = relative(item.baseDir, item.entry);
    return resolve(opts.outDir, rel.replace(/\.marko$/, '.js'));
  }
  return item.entry.replace(/\.marko$/, '.js');
}

function startWatch(entries, buildOne, label = '[watch]') {
  const watchers = [];
  const dirs = new Set();
  for (const item of entries) {
    for (const dep of item.deps) dirs.add(dirname(dep));
    const tagsDir = join(dirname(item.entry), 'tags');
    if (existsSync(tagsDir) && statSync(tagsDir).isDirectory()) dirs.add(tagsDir);
  }
  let timer = null;
  const trigger = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      for (const item of entries) {
        try {
          const res = buildOne(item);
          console.log(`${label} rebuilt ${relative(process.cwd(), res.outJs) || res.outJs} (${res.bytes} B, ${res.ms}ms)`);
        } catch (error) {
          console.error(`${label} error: ${error.message}`);
        }
      }
    }, 50);
  };
  for (const dir of dirs) {
    watchers.push(
      watch(dir, (_event, filename) => {
        if (!filename || filename.endsWith('.marko')) trigger();
      }),
    );
  }
  return () => {
    clearTimeout(timer);
    for (const w of watchers) w.close();
  };
}

function runBuild(args, defaultCheck) {
  const opts = parseBuildArgs(args, defaultCheck);
  const items = opts.targets.flatMap(discoverEntries);
  if (opts.out && items.length !== 1) {
    throw new Error('--out requires a single entry file');
  }
  const buildOne = item =>
    buildEntryFile({
      entry: item.entry,
      outJs: resolveOutJs(item, opts),
      runtime: opts.runtime,
      version: opts.version,
      emitSyntax: opts.emitSyntax,
      check: opts.check,
    });
  const built = [];
  for (const item of items) {
    const res = buildOne(item);
    built.push({ ...res, baseDir: item.baseDir });
    const rel = relative(process.cwd(), res.outJs) || res.outJs;
    console.log(opts.check ? `checked ${rel}` : `built ${rel} (${res.bytes} B, ${res.ms}ms)`);
  }
  if (opts.watch) {
    console.log(`[watch] watching ${built.length} ${built.length === 1 ? 'entry' : 'entries'}...`);
    const stop = startWatch(built, buildOne);
    const shutdown = () => {
      stop();
      process.exit(0);
    };
    process.on('SIGINT', shutdown);
    process.on('SIGTERM', shutdown);
  }
}

function runInspect(args) {
  let rawMode = null;
  let file = null;
  let runtime = null;
  let version = 5;
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '--runtime') runtime = args[++i];
    else if (a === '--version') version = parseVersion(args[++i]);
    else if (!rawMode) rawMode = a;
    else if (!file) file = a;
    else throw new Error(`unexpected argument: ${a}`);
  }
  if (!rawMode || !file) throw new Error('usage: starko inspect <syntax|ast|semantic|ir|plan|js> <file.marko>');
  const mode = rawMode.startsWith('--') ? rawMode : `--${rawMode}`;
  process.stdout.write(compile(file, mode, runtime, version));
}

function splitPassthrough(args) {
  const idx = args.indexOf('--');
  if (idx < 0) return { own: args, passthrough: [] };
  return { own: args.slice(0, idx), passthrough: args.slice(idx + 1) };
}

function runNshBridge(args, isDev) {
  const { own, passthrough } = splitPassthrough(args);
  let file = null;
  let outJs = null;
  let runtime = null;
  let version = 5;
  for (let i = 0; i < own.length; i++) {
    const a = own[i];
    if (isDev && (a === '-o' || a === '--out')) outJs = own[++i];
    else if (!isDev && a === '--js-out') outJs = own[++i];
    else if (a === '--runtime') runtime = own[++i];
    else if (a === '--version') version = parseVersion(own[++i]);
    else if (a.startsWith('-')) throw new Error(`unknown option: ${a}`);
    else if (!file) file = a;
    else throw new Error(`unexpected argument: ${a}`);
  }
  if (!file) throw new Error(`missing <file.marko>`);
  const absEntry = resolve(file);
  const targetJs = outJs ? resolve(outJs) : absEntry.replace(/\.marko$/, '.js');
  const buildOne = () => buildEntryFile({ entry: absEntry, outJs: targetJs, runtime, version });
  const res = buildOne();
  console.log(`built ${relative(process.cwd(), res.outJs) || res.outJs} (${res.bytes} B, ${res.ms}ms)`);
  if (!isDev) {
    const child = spawn('nsh', ['build', res.outJs, ...passthrough], { stdio: 'inherit' });
    child.on('exit', (code, signal) => {
      if (signal) process.kill(process.pid, signal);
      process.exit(code ?? 0);
    });
    return;
  }
  const stop = startWatch([res], buildOne, '[dev]');
  const child = spawn('nsh', ['dev', res.outJs, ...passthrough], { stdio: 'inherit' });
  const forward = sig => child.kill(sig);
  process.on('SIGINT', forward);
  process.on('SIGTERM', forward);
  child.on('exit', (code, signal) => {
    stop();
    if (signal) process.kill(process.pid, signal);
    process.exit(code ?? 0);
  });
}

if (import.meta.main) {
  const [cmd, ...rest] = process.argv.slice(2);
  try {
    if (!cmd || cmd === '-h' || cmd === '--help') {
      console.log(usage());
    } else if (cmd === '-V' || cmd === '--version') {
      const { version } = JSON.parse(readFileSync(join(repoRoot, 'package.json'), 'utf8'));
      console.log(`starko ${version}`);
    } else if (cmd === 'build') {
      runBuild(rest, false);
    } else if (cmd === 'check') {
      runBuild(rest, true);
    } else if (cmd === 'inspect') {
      runInspect(rest);
    } else if (cmd === 'dev') {
      runNshBridge(rest, true);
    } else if (cmd === 'bundle') {
      runNshBridge(rest, false);
    } else {
      throw new Error(`unknown command: ${cmd}\n${usage()}`);
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
