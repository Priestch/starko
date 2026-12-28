# Starko

Starko 是一个面向 NSH（Native Shell）的实验性 UI 编译器。它使用 Marko 的模板语法，在编译期决定状态改变后要更新哪些原生节点。

以 [Counter.marko](Counter.marko) 为例，编译器把 `count++` 变成一次 setter 调用。setter 同步写入扁平 `scope` 数组，再把读取 `count` 的文本写入函数放进微任务队列。同一轮同步操作里连续加两次，状态累加两次，文本只需写一次。

## 从模板到原生 UI

1. Node 调用官方 Marko 编译器获取源码 AST，把支持的语法转换为版本化 JSON。
2. Rust 解析组件和变量绑定，分配状态与节点槽位，生成更新计划和 JavaScript。
3. NSH 在 QuickJS 中执行生成代码。共享运行时负责微任务去重、文本写入和动态区域复用，无需修改 NSH 引擎。

## 快速开始

需要 Node.js（实验使用 24）、支持 edition 2024 的 Rust 和 NSH CLI（实验使用 0.11.0）。在仓库根目录执行：

```sh
npm ci
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts
cargo build --locked

# 统一 Starko CLI（build / check / inspect / dev / bundle）
node starko.mjs inspect syntax Counter.marko
node starko.mjs inspect plan Counter.marko
node starko.mjs inspect js Counter.marko

# 编译单个入口或整个目录，并校验产物一致性
node starko.mjs build experiments/14-components/Cart.marko
node starko.mjs check experiments/14-components experiments/15-keyed-list experiments/16-scale-benchmark --emit-syntax

# 在 Linux 桌面热重载运行（监听 .marko 与 tags/）或打包 release 产物
node starko.mjs dev experiments/14-components/Cart.marko -- --target linux --offline
node starko.mjs bundle experiments/14-components/Cart.marko -- --release --out .nsh/out
```

`starko.mjs` 自动按需构建并缓存原生 `target/debug/starko` 二进制，无需每次 `cargo run`；`official.mjs` 作为兼容包装保留，直接让 Cargo 读取 `.marko` 文件仍走手写教学解析器。根目录的 `App.tsx` 加载早期 JS 编译器的计数器基线。

## 验证

```sh
npm run check:rust
npm run check:frontend
npm run check:builds
npm test
```

## 实验与边界

- [Marko 源码学习](MARKO-STUDY.md) 与 [Rust 编译实验](RUST-LAB.md)：从引用和绑定开始，跟踪一次点击如何到达原生节点。
- [静态组件透传](experiments/05-static-forwarding/analysis.md)：在受限条件下，五层组件和直接写文本生成逐字节相同的 JS。
- [动态组件](experiments/10-dynamic-components/Lifecycle.marko)、[购物车](experiments/11-shopping-cart/Cart.marko) 与 [组件化购物车](experiments/14-components/Cart.marko)：支持条件分支 `<else>`/`<else-if>`、多 props、零闭包回调、动态组件局部 `const`，以及 [按位切片](experiments/13-region-slicing/analysis.md) 和 [Keyed 列表](experiments/15-keyed-list/analysis.md)（`<for by=...>` 随 key 迁移组件状态，普通 `<for>` 按位置复用）。
- [购物车三组对照](experiments/12-comparison/analysis.md) 与 [200 行规模基准](experiments/16-scale-benchmark/analysis.md)：比较 NSH Signal、Starko 和手写静态实现。Signal 仅用于独立对照组。工作量计数和产物体积不能代替耗时或内存测量。

Starko 只支持 Marko 和 JavaScript 的一部分语法。完整的剪枝和表达式内联目前限于静态纯数值区域。
