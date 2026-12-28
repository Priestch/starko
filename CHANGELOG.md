# Changelog

All notable changes to Starko will be documented in this file.

## [0.1.0] - 2026-12-29

First preview release of Starko, an experimental Marko-to-Rust-to-NSH static UI compiler with zero runtime reactive graph.

### Compiler & IR
- Added teaching Marko subset parser ([src/parser.rs](src/parser.rs)) and official `@marko/compiler` Source AST frontend ([experiments/04-official-ast-nsh/frontend.mjs](experiments/04-official-ast-nsh/frontend.mjs)) supporting versioned JSON syntax v1–v5.
- Implemented Rust static lowering, slot allocation, semantic IR liveness/inlining/DCE (`--semantic`), and root-level `UpdatePlan` grouping (`--plan`).
- Added v5 syntax capabilities: `<if>` / `<else-if>` / `<else>`, dynamic component instances with multi-props, zero-closure event callbacks (`onX() {}`, `input.onX()`, `onPress=input.onX`), local `<let>` & `<const>`, keyed `<for by=...>` (`by="field"` / `by=(x => key)`), and pure expression primitives (`range`, `map`, `filter`, `sum`, ternary `?:`).
- Implemented compile-time 31-bit bitmask region slicing (`item`, `index`, and up to 30 outer captures), `Op::StaticText`, non-escaping `NodeRef::Local` hoisting, and empty `update` elision.

### Runtime (`nsh-marko-rt.js`)
- Implemented flat array `scope` storage, synchronous state writes with microtask `queue` deduplication, `!scope.length` liveness guards, `choose` branch switching, positional `reconcile`, and $O(N \log N)$ Longest Increasing Subsequence (LIS) minimal-move `reconcileKeyed` with duplicate-key detection.
- Kept runtime and generated output strictly free of reactive graph primitives (`signal`, `memo`, `computed`, `effect`, `bindProp`).

### CLI & Tooling
- Added unified executable CLI [starko.mjs](starko.mjs) with automatic mtime-cached native Rust binary builds and commands: `build` (`--out`, `--out-dir`, `--emit-syntax`, `--check`, `--watch`), `check`, `inspect`, `dev`, `bundle`, and `--version`.
- Kept [official.mjs](official.mjs) as a compatible wrapper delegating to [starko.mjs](starko.mjs).
- Added npm helper scripts in [package.json](package.json) (`check:rust`, `check:frontend`, `check:builds`, `test`).

### Benchmarks & Verification
- Verified byte-for-byte equivalence across static forwarding/inlining baselines and behavioral equivalence across 2–200 row Signal vs Compiled NSH apps.
- Measured 200-row scale benchmark ([experiments/16-scale-benchmark/analysis.md](experiments/16-scale-benchmark/analysis.md)) on `nsh 0.11.1 --release --trace`: Starko beats `Signal200.tsx` on first frame (`1.59×`), GC (`3.96×` less), and all 9 tested interactions (`1.17×`–`3.20×`, including `1.86×` on `SwapEnds` via LIS).
- Verified with 57 Rust tests, `clippy -D warnings`, frontend + CLI tests ([starko.test.mjs](starko.test.mjs)), 12 experiment `build.mjs --check` suites, 4 `observe.mjs` runtime probes, and 46 `nsh test --release` tests.

### Known `0.1.0` Boundaries
- Source repository release only (not published as an npm package).
- No dynamic `class`/style props, form inputs, parameterized event callbacks, or component `children` slots yet.
- Full semantic pruning/inlining applies to static numeric root regions; `nsh:rt` 0.11 lacks static `setText` / `remove`.
