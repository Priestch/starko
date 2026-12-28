// Compatible wrapper over starko.mjs for older experiment scripts.
import { compile as starkoCompile, syntax as starkoSyntax } from './starko.mjs';

export function syntax(entry, version = 4) {
  return starkoSyntax(entry, version);
}

export function compile(entry, mode, runtime, version = 5) {
  return starkoCompile(entry, mode, runtime, version);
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
