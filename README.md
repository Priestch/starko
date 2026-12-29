# Starko

**Write native UIs in Marko. Let the compiler figure out what needs to update.**

Starko is an experimental UI compiler for [NSH (Native Shell)](https://github.com/nsh-dev/nsh). It turns a subset of Marko templates into JavaScript that creates and updates native controls. No browser or changes to the NSH engine are required.

## What does Starko do?

Here’s a complete [counter](Counter.marko):

```marko
<let/count=0>

<View class="flex-1 items-center justify-center gap-4 p-6">
  <Text class="text-2xl font-bold">Count: ${count}</Text>
  <Button title="+1" onPress() { count++ } />
</View>
```

Press `+1` and the label changes from `Count: 0` to `Count: 1`. The button stays the same. You wrote `count++`, so how does the app know which control to update?

With NSH signals, the runtime tracks which parts of the UI read `count` and notifies them when it changes. Starko finds that relationship **at compile time**. It sees that only the label reads `count`, so it generates a click handler that increments the counter and schedules a text update for that label.

The app still needs a small runtime. For example, if a handler increments `count` twice, both increments take effect immediately, but the queued text update runs once and reads the final value. The runtime never has to build a subscription graph to discover which label depends on `count`.

## Why try this?

NSH runs JavaScript in QuickJS. Moving dependency tracking into the compiler could reduce the work QuickJS does at startup and during interactions. The trade-off is that the compiler has to generate more application-specific code.

The experiments explore where that trade-off pays off and what still needs to happen at runtime:

- [Shopping cart](experiments/14-components/Cart.marko): When a quantity changes, how do the item subtotal and cart total stay in sync?
- [Keyed list](experiments/15-keyed-list/KeyedCart.marko): When items move, how does each component keep its own state?
- [200-row benchmark](experiments/16-scale-benchmark/analysis.md): How much time and bytecode does each approach cost on the same workload?

## Quick start

Version `0.1.0` is a source preview, not a published npm package. From the repository root, use Node.js 24.2+, a Rust toolchain supporting edition 2024, and the NSH CLI (tested with `0.11.1`).

```sh
npm ci
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts
cargo build --locked
npm link
starko --version
```

`npm link` adds the `starko` command to npm’s global bin directory and points it at this checkout. Keep the checkout in place and make sure that directory is on your `PATH`. You should see `starko 0.1.0`. If you prefer not to install a global command, use `./starko.mjs` instead of `starko` from the repository root.

To see what the compiler generates, print the JavaScript for the counter:

```sh
starko inspect js Counter.marko
```

To run an interactive example on Linux, start the shopping cart:

```sh
starko dev experiments/14-components/Cart.marko -- --target linux --offline
```

Change a quantity and watch the totals update. The dev command also watches the entry template and `tags/*.marko` components, recompiling them when you save.

### CLI reference

```sh
starko --version

# Inspect the parsed template, intermediate representation, and update plan
starko inspect syntax Counter.marko
starko inspect ir experiments/14-components/Cart.marko
starko inspect plan experiments/14-components/Cart.marko

# Compile a file, compile a directory, or watch for changes
starko build experiments/14-components/Cart.marko
starko build path/to/src --out-dir dist/
starko build path/to/App.marko --watch

# Check generated JavaScript and syntax snapshots against their sources
starko check experiments/14-components experiments/15-keyed-list experiments/16-scale-benchmark --emit-syntax

# Produce a release bundle (bundle.js and bundle.nshc)
starko bundle experiments/14-components/Cart.marko -- --release --out .nsh/out
```

[The CLI](starko.mjs) rebuilds `target/debug/starko` when the Cargo manifest, lockfile, or Rust sources change. Set `STARKO_BIN` to use a different binary. [official.mjs](official.mjs) is a compatibility wrapper. Running `cargo run -- --ast <file.marko>` directly uses the earlier handwritten parser instead of the official Marko frontend.

## What works in v0.1.0

Starko supports a subset of Marko (syntax format v5), not arbitrary JavaScript or the full Marko component model.

| Feature | Supported today |
| --- | --- |
| State | `<let>` for mutable state, `<const>` for derived values, immutable array and object updates with spread and `.slice()` |
| Components | Isolated local state, multiple input props, local derived values, zero-argument callbacks, and component creation and disposal inside branches and lists |
| Control flow | `<if>`, `<else-if>`, `<else>`, and `<for>` with positional reuse or keys (`by="id"` or `by=(x => x.id)`) |
| Expressions | Arithmetic, comparisons, boolean operators, ternaries, `.length`, `range`, `map`, `filter`, and `sum` |

Without a key, row state stays at its position. With a key, state follows the item when it moves. Duplicate keys raise a runtime error.

Dynamic classes and styles, form inputs, callbacks with arguments such as `onSelect(id)`, and component children or slots are not yet supported.

## Performance: a 200-row keyed list

The [benchmark](experiments/16-scale-benchmark/analysis.md) compares the same interactions in [NSH with signals](experiments/16-scale-benchmark/Signal200.tsx) and [Starko](experiments/16-scale-benchmark/Scale200.marko). Each row has local edit state. Times are medians of five headless runs on Linux with NSH `0.11.1` and `--release --trace`. Lower is better.

| Measurement (µs) | NSH signals | Starko |
| --- | ---: | ---: |
| First frame: JavaScript evaluation | 7,862 | 4,276 |
| First frame: total | 22,499 | 14,168 |
| Garbage collection | 2,279 | 575 |
| Increment the first row | 145 | 75 |
| Edit the middle row | 85 | 42 |
| Increase tax across all 200 rows | 1,062 | 805 |
| Swap the first and last rows | 309 | 166 |
| Prepend a row | 2,051 | 1,756 |
| Enable / disable filter | 3,605 / 9,780 | 1,805 / 5,289 |
| Clear / rebuild list | 5,485 / 14,555 | 1,713 / 7,077 |

On this workload, Starko reduced first-frame time from **22.5 ms to 14.2 ms**, but the release bytecode was **nearly twice as large** (8,008 vs. 4,045 bytes). Release JavaScript grew from 2,916 to 6,575 bytes. These measurements compare two implementations of one application; they don't isolate the cost of dependency tracking or predict results for other apps.

## How it works

1. **Parse the template.** The [frontend](experiments/04-official-ast-nsh/frontend.mjs) uses `@marko/compiler` to read the source syntax tree, collects components from `tags/`, and passes versioned JSON to Rust.
2. **Plan updates and generate JavaScript.** The [Rust backend](src/main.rs) resolves names, assigns storage slots, and identifies the state each UI update reads. It groups updates that depend on the same slots and generates code to schedule them. Full pruning and inlining currently apply only to static root regions with pure numeric expressions.
3. **Apply changes at runtime.** The [shared runtime](nsh-marko-rt.js) deduplicates queued updates, replaces text, switches branches, and matches list rows. The compiler knows which values a row reads, but only the running app knows which keys are present and in what order.

For keyed lists, `reconcileKeyed` uses a longest increasing subsequence to minimize row moves in O(N log N) time. Positional lists skip the key map. Generated row updates use bitmasks to distinguish item, index, and outer-scope changes, falling back to broader updates when the mask fills up.

A scheduled text update is not necessarily one engine operation. NSH 0.11 does not expose static `setText` or `remove` primitives, so replacing the counter’s text child still takes six engine operations.

## Explore the experiments

The [Marko source notes](MARKO-STUDY.md) and [Rust compiler lab](RUST-LAB.md) cover the design and experiments in Chinese. See the [changelog](CHANGELOG.md) for release history and [development notes](CLAUDE.md) for repository conventions.

- [03](experiments/03-props-forwarding/analysis.md) and [05](experiments/05-static-forwarding/analysis.md): Compile five layers of prop forwarding to the same JavaScript as a direct reference.
- [08](experiments/08-update-plan/): Turn dependency information into an update plan.
- [10](experiments/10-dynamic-components/Lifecycle.marko), [11](experiments/11-shopping-cart/Cart.marko), and [14](experiments/14-components/analysis.md): Explore component lifetimes and build a shopping cart.
- [12](experiments/12-comparison/analysis.md) and [13](experiments/13-region-slicing/analysis.md): Compare three implementations and narrow the work done inside each row.
- [15](experiments/15-keyed-list/analysis.md) and [16](experiments/16-scale-benchmark/analysis.md): Preserve row identity, minimize moves, and measure performance at 200 rows.

## Verification

```sh
npm run check:rust      # Formatting, Clippy, and Rust tests
npm run check:frontend  # Frontend and CLI tests
npm run check:builds    # Check generated experiment files
npm test                # NSH end-to-end and workload tests in release mode
```
