---
title: Get started
order: 1
description: Compile a Marko counter and run a native shopping cart on Linux.
---

Starko turns Marko templates into JavaScript for NSH (Native Shell). NSH creates the native controls. You don’t need a browser or a modified NSH engine to run the app.

## Install from source

The first release is a source preview. Start in the root of a [Starko checkout](https://github.com/Priestch/starko) with Node.js 24.2+, Rust with edition 2024 support, and the [NSH CLI](https://github.com/nsh-dev/nsh) (tested with 0.11.1).

```sh
npm ci
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts
cargo build --locked
npm link
starko --version
```

`npm link` adds the `starko` command to npm’s global bin directory and points it at this checkout. Keep the checkout in place and make sure that directory is on your `PATH`. You should see `starko 0.1.0`. If you prefer not to install a global command, use `./starko.mjs` instead of `starko` from the repository root.

Node.js runs the CLI and the Marko parser installed by the second `npm ci` command. Cargo builds the Rust compiler backend. Neither Node.js nor Cargo runs inside your native app.

Run `starko --help` for the full command list, or see the [CLI reference](./cli).

## Run the counter

Open `Counter.marko`. The label reads `count`, and the button writes it.

```html
<let/count=0>

<View class="flex-1 items-center justify-center gap-4 p-6">
  <Text class="text-2xl font-bold">Count: ${count}</Text>
  <Button title="+1" onPress() { count++ } />
</View>
```

On Linux, start the development host:

```sh
starko dev Counter.marko -- --target linux --offline
```

Press **+1**. The label should change from `Count: 0` to `Count: 1`. Try changing the initial value in the template and saving it. The dev command watches the template and recompiles it.

## Inspect the result

Stop the dev server, then print the generated JavaScript without writing a file:

```sh
starko inspect js Counter.marko
```

Look for the setter that writes the new value and the queued function that updates the text. The button title stays constant, so it needs no update.

## Try a larger app

```sh
starko dev experiments/14-components/Cart.marko -- --target linux --offline
```

Change a quantity. The item subtotal and the cart total both depend on that edit. Remove every item to see the empty state.
