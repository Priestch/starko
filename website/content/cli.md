---
title: Starko CLI
order: 2
description: Run, compile, check, inspect and bundle Marko templates with the starko command.
---

The `starko` command is the entry point for developing native apps. [Install it from source](./start) with `npm link` after setting up the dependencies, then run these examples from the repository root.

```sh
starko --version
starko --help
```

## dev

Compile an entry template, watch it and its components for changes, and start the NSH development host. Arguments after `--` go to NSH.

```sh
starko dev Counter.marko
starko dev experiments/14-components/Cart.marko -- --target linux --offline
```

## build

Generate JavaScript without launching NSH. By default, `Counter.marko` produces `Counter.js` next to the template. Use `-o` for one file or `--out-dir` for a directory. Directory builds skip `tags/` because those files are components, not entry points.

```sh
starko build Counter.marko
starko build Counter.marko -o dist/Counter.js --watch
starko build experiments/14-components --out-dir dist/cart --emit-syntax
```

## check

Compare existing JavaScript with a fresh compilation without overwriting it. Add `--emit-syntax` to compare syntax snapshots too. Missing or stale files cause a nonzero exit code.

```sh
starko check experiments/14-components --emit-syntax
```

## inspect

Print one compilation stage without writing files. Choose `syntax` for the frontend JSON, `ast` for the expanded template, `semantic` for storage decisions on static numeric templates, `ir` for slots, `plan` for update scheduling, or `js` for generated JavaScript.

```sh
starko inspect plan Counter.marko
starko inspect js Counter.marko
```

## bundle

Compile the template, then run the NSH bundler. `--js-out` sets the intermediate JavaScript path. The `--out` after `--` sets the NSH output directory.

```sh
starko bundle Counter.marko -- --release --out .nsh/out
```

## Which executable should I use?

Use the command linked by npm, not `target/debug/starko`. The linked CLI runs the official Marko frontend with Node.js and invokes the Rust backend automatically. The Rust binary alone uses a different parser for `.marko` input. Set `STARKO_BIN` to select a prebuilt backend without replacing the CLI.
