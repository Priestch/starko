---
title: The 200-row benchmark
order: 4
description: Compare startup, interaction time and release size for NSH signals and Starko.
---

The same 200-row list was implemented twice: once with NSH signals and once with Starko. Each row has local edit state. The workload checks that both versions show the same text after each of ten interactions.

## Results

On this workload the first frame took 14.2 ms with Starko and 22.5 ms with signals. The trade-off was a larger release bundle: 8,008 bytes of QuickJS bytecode instead of 4,045.

These are medians of five headless Linux runs using NSH 0.11.1 in release mode with tracing. Times are in microseconds; lower is better.

| Measurement | NSH signals | Starko |
| --- | ---: | ---: |
| First frame, JS evaluation | 7,862 | 4,276 |
| First frame, total | 22,499 | 14,168 |
| Garbage collection | 2,279 | 575 |
| Increment first row | 145 | 75 |
| Edit middle row | 85 | 42 |
| Change tax for all rows | 1,062 | 805 |
| Swap ends | 309 | 166 |
| Prepend | 2,051 | 1,756 |
| Enable filter | 3,605 | 1,805 |
| Disable filter | 9,780 | 5,289 |
| Clear | 5,485 | 1,713 |
| Rebuild | 14,555 | 7,077 |

The measurements compare two implementations of one app. They do not isolate the cost of dependency tracking. In particular, both versions recorded 32 mount items when swapping the first and last rows, even though elapsed times differed.

## Reproduce the comparison

After installing the compiler dependencies, run these commands from the repository root:

```sh
D=experiments/16-scale-benchmark
starko check "$D" --emit-syntax
nsh test "$D/workload.test.tsx" --release
node "$D/bench.mjs"
```

The first command checks generated files. The second verifies the workload. The last runs the experiment’s standalone Node.js timing script, not a Starko subcommand. See `analysis.md` in the experiment directory for the original measurements and caveats.
