# Starko (`v0.1.0`)

Starko 是一个面向 [NSH（Native Shell）](https://github.com/nsh-dev/nsh) 的编译期静态 UI 编译器，使用 Marko 模板语法编写界面，在编译期确定状态变更与原生节点更新路径，无需在运行时维护响应式依赖图（无 `signal` / `memo` / `effect` / `bindProp`）。

以 [Counter.marko](Counter.marko) 为例：编译器将 `count++` 生成为一次直接写入扁平 `scope` 数组的 setter，并将读取 `count` 的写入函数放入微任务队列。同一同步事件内连续多次修改状态只会累加赋值，微任务末尾按编译期静态位掩码与更新计划统一冲刷一次原生节点。

---

## 编译管线

1. **官方 Marko 前端**（[frontend.mjs](experiments/04-official-ast-nsh/frontend.mjs)）：调用 `@marko/compiler` 获取源码 AST，收集 `tags/*.marko` 组件依赖，输出版本化语法 JSON（v5）。
2. **Rust 静态后端**（[src/](src/main.rs)）：完成词法绑定、作用域与槽位分配、语义 IR 剪枝/内联、根级 `UpdatePlan` 分组、区域位掩码切片与 JS 代码生成。
3. **零响应式共享运行时**（[nsh-marko-rt.js](nsh-marko-rt.js)）：提供微任务去重（`queue`）、文本节点替换（`writeText`）、多分支切换（`choose`）、普通 `<for>`（`reconcile`）与 $O(N \log N)$ LIS 最小移动 keyed `<for>`（`reconcileKeyed`），直接运行于 NSH / QuickJS，无需修改 NSH 引擎。

---

## 快速开始

环境要求：Node.js 24+、Rust（edition 2024）、NSH CLI（测试基线 `0.11.1`）。

```sh
# 1. 安装编译期依赖并构建 Rust 编译器
npm ci
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts
cargo build --locked

# 2. 查看 CLI 版本与各阶段中间表示
node starko.mjs --version
node starko.mjs inspect syntax Counter.marko
node starko.mjs inspect ir experiments/14-components/Cart.marko
node starko.mjs inspect plan experiments/14-components/Cart.marko
node starko.mjs inspect js Counter.marko

# 3. 本地开发热重载（自动监听入口 .marko 与 tags/*.marko 并拉起 nsh dev）
node starko.mjs dev experiments/14-components/Cart.marko -- --target linux --offline

# 4. 单文件 / 目录编译与一致性校验
node starko.mjs build experiments/14-components/Cart.marko
node starko.mjs build path/to/src --out-dir dist/
node starko.mjs build path/to/App.marko --watch
node starko.mjs check experiments/14-components experiments/15-keyed-list experiments/16-scale-benchmark --emit-syntax

# 5. 打包 QuickJS release 产物（bundle.js + bundle.nshc）
node starko.mjs bundle experiments/14-components/Cart.marko -- --release --out .nsh/out
```

`starko.mjs` 会比对 `Cargo.toml`、`Cargo.lock` 与 `src/**/*.rs` 的时间戳，按需构建并缓存原生 `target/debug/starko`（可用 `STARKO_BIN` 覆盖）。[official.mjs](official.mjs) 保留为兼容包装；直接执行 `cargo run -- --ast <file.marko>` 走早期手写教学解析器。

---

## `v0.1.0` 能力与边界

### 已支持能力（syntax v5）
- **状态与派生**：`<let/name=init>`、`<const/name=expr>`（支持根级与动态组件内局部 `const`）、不可变数组/对象更新（`[...arr]`、`{ ...obj }`、`.slice`）。
- **组件与生命周期**：固定位置组件展开与隔离、动态位置组件按行生命周期创建/销毁、多 `input` props（字面量折叠 + 动态 prop 按位独立刷新）、零参数事件回调（`onX() { ... }` / `input.onX()` / `onPress=input.onX`）。
- **控制流与列表**：`<if>` / `<else-if>` / `<else>`（单 `region` 锚点 + `choose`）、位置复用 `<for|item, i| of=arr>`、Keyed `<for|item, i| of=arr by="id">` 与 `by=(x => key)`（$O(N \log N)$ LIS 最小移动 + 组件身份随 key 迁移 + 重复 key 运行时报错）。
- **纯表达式原语**：`range(n)`、`map(arr, x => e)`、`filter(arr, x => e)`、`sum(arr, x => e)`、三元表达式 `c ? a : b`、基础算术/比较/布尔运算与 `.length`。
- **编译优化**：静态文本直写（`Op::StaticText`）、非逃逸宿主局部化（`NodeRef::Local`）、区域内 31 位静态位掩码切片（区分 `item`、`index` 与外层捕获，最多 30 个捕获，超出时安全回退）。

### 当前已知边界
- **发布形态**：当前为仓库源码预览版（`v0.1.0`），暂不作为独立 `npm publish` 包发布。
- **语法子集**：暂不支持动态 `class`/样式属性、表单输入控件、带参事件回调（如 `onSelect(id)`）与组件 `children` 插槽。
- **优化范围**：完整的语义剪枝与表达式内联（实验 08A–08C）限于静态纯数值根区域。
- **引擎原语**：`nsh:rt` 0.11 未导出静态 `setText` / `remove`，单次文本变更仍需 6 ops 替换 raw text 子节点（不改变行为与批处理语义）。

---

## 200 行规模基准（`Signal200.tsx` vs `Scale200.js`）

基于 200 行带局部组件状态（`edits`）的 keyed 列表应用，在 Linux 本机、`nsh 0.11.1` 无头模式 `--release --trace` 下连续 5 次运行的中位数实测结果（详情与边界见 [实验 16 分析](experiments/16-scale-benchmark/analysis.md)）：

| 阶段 / 交互 | `Signal200.tsx` (µs) | `Scale200.js` (Starko v5 + LIS) | 对比 |
|---|---:|---:|---|
| `first frame eval` | 7862 | **4276** | Starko **1.84×** 更快 |
| `first frame total` | 22499 | **14168** | Starko **1.59×** 更快 |
| `gc` | 2279 | **575** | Starko **3.96×** 更少 GC |
| `+ row0` (turn) | 145 | **75** | Starko **1.93×** 更快 |
| `EditMid` (turn) | 85 | **42** | Starko **2.02×** 更快 |
| `Tax+1` (turn, 200 行更新) | 1062 | **805** | Starko **1.32×** 更快 |
| `SwapEnds` (turn) | 309 | **166** | Starko **1.86×** 更快 |
| `Prepend` (turn) | 2051 | **1756** | Starko **1.17×** 更快 |
| `Filter on` / `Filter off` | 3605 / 9780 | **1805** / **5289** | Starko **2.00×** / **1.85×** 更快 |
| `Clear` / `Rebuild` | 5485 / 14555 | **1713** / **7077** | Starko **3.20×** / **2.06×** 更快 |

Release 产物体积：`Signal200.tsx` 为 `2916 B JS / 4045 B nshc`；`Scale200.js` 为 `6575 B JS / 8008 B nshc`。在 200 行规模下，Signal 的订阅图构建/清理 JS 开销显著高于 Starko 的扁平 `scope` 数组与静态位掩码调度；LIS 最小移动使 `SwapEnds` 的 `mountItems` 与 Signal 持平（均为 `32`）。

---

## 目录导航与学习路径

- **核心入口**：[starko.mjs](starko.mjs)（统一 CLI）、[nsh-marko-rt.js](nsh-marko-rt.js)（共享静态运行时）、[src/](src/main.rs)（Rust 编译器后端）、[CHANGELOG.md](CHANGELOG.md)
- **技术文档**：[Marko 源码学习](MARKO-STUDY.md) · [Rust 编译实验手册（实验 01–16）](RUST-LAB.md) · [开发规范](CLAUDE.md)
- **关键实验**：
  - [实验 03](experiments/03-props-forwarding/analysis.md) / [实验 05](experiments/05-static-forwarding/analysis.md)：五层组件透传与直写版逐字节等价
  - [实验 08](experiments/08-update-plan/analysis.md)：Semantic IR 与根级 Update Plan
  - [实验 10](experiments/10-dynamic-components/Lifecycle.marko) / [实验 11](experiments/11-shopping-cart/Cart.marko) / [实验 14](experiments/14-components/analysis.md)：动态组件生命周期与组件化购物车
  - [实验 12](experiments/12-comparison/analysis.md) / [实验 13](experiments/13-region-slicing/analysis.md)：三组对照与按位掩码切片
  - [实验 15](experiments/15-keyed-list/analysis.md) / [实验 16](experiments/16-scale-benchmark/analysis.md)：Keyed 列表身份迁移、LIS 最小移动与 200 行规模基准

---

## 验证

```sh
npm run check:rust      # cargo fmt --check + clippy -D warnings + 57 个 Rust 单测
npm run check:frontend  # 前端规范化测试 + starko.test.mjs CLI 测试
npm run check:builds    # 全部实验目录 build.mjs --check
npm test                # nsh test --release（46 个端到端与工作量测试）
```
