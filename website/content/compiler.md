---
title: How updates work
order: 2
description: Follow a state change from a Marko template to a native text update.
---

## Find the readers

In the counter, `count++` writes a value and `Count: ${count}` reads it. An NSH signal tracks readers as the app runs. Starko connects these two sites while compiling the template instead.

The official Marko frontend parses the source. The Rust backend resolves each name to its declaration, allocates storage slots and works out which updates depend on each slot. You can inspect each step:

```sh
node starko.mjs inspect syntax Counter.marko
node starko.mjs inspect ir Counter.marko
node starko.mjs inspect plan Counter.marko
node starko.mjs inspect js Counter.marko
```

## Run the handler

Suppose the button runs `count++; count++`. The first write changes the value from 0 to 1. The second sees 1 and writes 2. Both schedule the same text update for the same counter instance. The runtime deduplicates it and reads 2 when the microtask runs.

This is batching within a synchronous handler, not throttling across frames. One text update can still take several native operations: NSH 0.11 replaces the raw text child rather than exposing a direct text setter.

## Keep state with the right row

The compiler can tell which values a row reads. It cannot predict the order of tomorrow’s shopping cart. The runtime matches rows when the list changes.

- Without a key, state stays at its position. Swap two products and the first row still owns the first row’s state.
- With `by="id"`, state travels with the product. Keys must be unique. The runtime uses a longest increasing subsequence to minimize moves.

Try swapping rows in `experiments/15-keyed-list/KeyedCart.marko` after editing one of them.

## Current limits

Starko supports a subset of Marko: local state, derived values, conditionals, lists, component inputs and zero-argument callbacks. Replace arrays and objects instead of mutating them in place. Dynamic styles, form inputs, callbacks with arguments and component children are not supported yet. Full expression inlining and pruning are limited to static roots with pure numeric expressions.
