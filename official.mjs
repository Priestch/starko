// One Source AST frontend for the native subset. Rust still owns binding and lowering.
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { collect } from './experiments/05-static-forwarding/build.mjs';

export function syntax(entry, version = 4) {
  return collect(resolve(entry), version);
}

export function compile(entry, mode, runtime, version = 5) {
  const input = JSON.stringify(syntax(entry, version), null, 2) + '\n';
  if (mode === '--syntax') return input;
  return execFileSync('cargo', [
    'run', '-q', '--locked', '--offline', '--', mode, '-', ...(runtime ? [runtime] : []),
  ], { cwd: import.meta.dirname, input, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'] });
}

if (import.meta.main) {
  const [mode, entry, runtime, ...extra] = process.argv.slice(2);
  if (!['--syntax', '--ast', '--semantic', '--ir', '--plan', '--js'].includes(mode) ||
      !entry || (runtime && mode !== '--js') || extra.length) {
    console.error('usage: node official.mjs --syntax|--ast|--semantic|--ir|--plan|--js FILE.marko [JS_RUNTIME_PATH]');
    process.exitCode = 1;
  } else {
    try {
      process.stdout.write(compile(entry, mode, runtime));
    } catch (error) {
      console.error(error.stderr ? `${entry}: ${error.stderr.trim()}` : error.message);
      process.exitCode = 1;
    }
  }
}
