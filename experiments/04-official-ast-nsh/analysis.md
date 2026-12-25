# 实验 04：把 Marko 模板交给 Rust，而不是让 Rust 再解析一遍

**问题**：能否保留 Marko 的标签、表达式和事件方法语法，又让 NSH 只执行编译好的写入路径？**可以，两个样例都已在 NSH 0.11.0（02c8f4f）无头宿主上跑通。** Marko 负责解析，Rust 决定依赖和执行顺序，最终入口不加载 Marko DOM 运行时。点击 `+1` 只改变两个原有文本宿主；批量写入的例子还能区分事件内读到的旧派生值和事件后显示的新值。

## 先看一个名字出现的三个位置

在 `App.marko` 里，`count` 声明以后又出现三次。写 Babel 插件时可以用 visitor 找到三个 `Identifier`，但不能一律把它们变成更新回调：

- `<const/doubled=count * 2>` 的 `BinaryExpression` 读 `count`。依赖的目标是一个**值**，还没有原生节点。
- `<Text>Count: ${count}</Text>` 的 `MarkoPlaceholder` 直接读 `count`。依赖的目标是**宿主文本**。
- `onPress() { count++ }` 是标签属性里的 `FunctionExpression`。它的 `UpdateExpression` 要在点击时读写 `count`，不能在 `count` 变化后再自动执行一次。

`frontend.mjs` 调用 `@marko/compiler` 5.46.0，传入 `@marko/runtime-tags` 6.6.0 的 translator，选择 `output: 'source', ast: true, code: false`。只使用语法树，不生成 Marko DOM 模块。`normalize` 类似一个按父节点上下文分工的 visitor：把标签、正文、插值和事件分开访问，丢弃位置及 taglib 对象，输出版本号为 1 的 JSON。比如 `count * 2` 传的是 `{"mul":[{"read":"count"},{"number":2}]}`，不是一段交给 Rust 拼接的 JS 字符串。独立数字自增语句脱糖为加一再赋值；不处理表达式中自增的返回值。

## Rust 决定存储和更新顺序

`src/official.rs` 把 JSON 解码成与教学解析器共用的 `Template`。此时 `count` 还是名字。`src/semantic.rs` 给声明编号并分析读取，`src/ir.rs` 的 `lower` 决定哪些值占槽。`<let>` 初值只读一次；`<const>` 不能赋值。声明只可引用更早的名字，因此声明顺序就是合法的计算顺序（拓扑序），不用在运行时排序。

实验 04 最初用 `scope[1]` 存储 `doubled`、`scope[13]` 存储脏标志。08B 后这两个槽都消失了。当前 `App.syntax.json` 的 `--ir` 节选：

```text
count = scope[0] -> write0_0, write0_1

block 0: 12 slots, captures {}
```

对照 [App.js](App.js) 第 6–25 行：`set0` 同步写 `scope[0]`。08B 时直接排队两个 writer；08C 的 `--plan` 识别出两者都只读 `count`，现在只排队 `group0_0`，再由它调用 `write0_0` 和 `write0_1`。后者内联 `scope[0] * 2`，没有 `update0`。两个文本宿主存放在数组下标 2 和 5；这不是 trace 的宿主 ID。按钮标题 `write0_2` 只在初次挂载时写入。

`src/emit.rs` 对仍需存储并跟随状态更新的派生值生成一个模块级 `update0`。setter 同步改值并将对应标志置真，`queue(scope, update0)` 按实例和函数身份去重。微任务先读取并清除标志，再依次计算受影响的派生值，最后执行受影响的 writer。派生结果不变时，不传播到只读它的下游。这个方案会检查生成的条件，**不是**宣称每次只需常数时间。没有派生值的原有模板仍直接排队 writer。

## 为什么另做 Batch.marko？

对照 Marko 源码 `packages/runtime-tags/cheatsheet.md` 第 3 条和 `src/__tests__/fixtures/assign-multiple-derived-chain/`。官方快照使用 `_or`、`_const` 等组合多个上游；这里检验的是相关时序，不复制官方运行时。

`Batch` 先改 `offset`，再连续两次 `count++`，最后执行 `seen = doubled`。如果 setter 各自按入队顺序安排计算，`total` 就可能先于 `doubled` 执行。若把派生值改成每次 setter 立即计算，`seen` 又会读到错误的版本。这两个错误在普通 `+1` 里都不容易暴露。

[Batch.js](Batch.js) 第 27–45 行显示，虽然事件先改 `offset`，`update0` 仍先算 `doubled`。08B 后 `total` 内联为 `scope[3] + scope[1]`，合并文本依赖 `count`、`offset` 和 `doubled`，生成的是一个 `if (changed0 || changed1 || changed3) write0_0(scope)`，不是三次调用。与 `App` 不同，`seen = doubled` 要在事件里读取上次渲染的值，不能内联 `doubled`。

## 原生实测

`App` 初次挂载时 ID 4、8、14 分别显示 `Count: 0`、`Doubled: 0`、`+1`。第一次点击的 trace（省去耗时与几何信息）：

```text
perf commit: 12 ops, …, 2 mount items, 6 nodes
── press(+1): 2 items
   Text { id: 4, text: "Count: 1", … }
   Text { id: 8, text: "Doubled: 2", … }
```

两个宿主 ID 保持不变，没有按钮、布局或结构变更项。`writeText` 仍以替换 raw text 的方式更新内容，所以 **2 条宿主更新不是 2 条引擎 SetText**。无头测试连续点击了 11 次，每一步都断言两段文本与按钮标题。

`Batch` 在另一个独立实例里运行。下表只统计每次事件后的提交，不含初次挂载：

| 操作 | Now / total | Seen | 更新的宿主 ID | mount items | 引擎 ops |
|---|---|---|---|---:|---:|
| 第一次 Batch | 2 / 5 | 0 | 4 | 1 | 6 |
| 第二次 Batch | 4 / 10 | 4 | 4、8 | 2 | 12 |
| Offset | 4 / 11 | 4 | 4 | 1 | 6 |

第二次 `Batch` 的 `Seen: 4` 尤其关键：第一次的 `0` 可能只是初值没动，第二次读出 `4` 而非 `8`，说明事件确实读到了前一次冲刷完成的 `doubled`。宿主 trace 记录的是可见变更，不是 JS 函数调用计数。

## 复现（项目根目录）

```sh
D=experiments/04-official-ast-nsh
npm ci --prefix "$D" --ignore-scripts
node "$D/frontend.mjs" "$D/App.marko" --ast
node "$D/build.mjs"
cargo run -q --offline -- --ast "$D/App.syntax.json"
cargo run -q --offline -- --ir "$D/App.syntax.json"
cargo run -q --offline -- --ir "$D/Batch.syntax.json"
npm test --prefix "$D"
cargo test --offline
nsh check App.tsx
nsh test "$D/Native.test.tsx"
printf '%s\n' 'await app.press("+1")' | nsh test "$D/App.js" --trace
nsh test "$D/Native.test.tsx" --filter 'reverse-order' --trace
```

`build.mjs` 从两个模板生成同目录的 `*.syntax.json` 和 `*.js`，再用 `--check` 可验证两段产物是否仍与源码一致。Rust 的 `--offline` 要求已缓存锁文件中的 crates。直接传 `.marko` 给 Rust 仍走教学解析器，不等于调用官方前端。`nsh check` 使用根目录的 TS 入口及其 `tsconfig.json`，不验证 Marko 和生成的 JS。

**直接别名与派生值（08A 已修复）**：`Batch` 验证的是 `doubled=count * 2`，不能推广到直接别名。用 `<const/a=count/>` 和 `count++; seen = a`，从 0 首次点击，官方 Marko 的 `seen` 为 1，旧 Rust 后端为 0。换成 `a=count + 0`，两边均为 0。见 [源码课 08](../../MARKO-STUDY.md) 和[对照探针](../03-props-forwarding/finalize-references.mjs)。08A 让直接别名读取原槽，[Timing.marko](../07-semantic-ir/Timing.marko) 在同一事件中分别读到 1 和 0，`Batch` 的生成物不变。

本次验证：前端 2/2、两套 JSON 和 JS 的重建一致性检查、Rust 9/9、格式与 Clippy、根目录类型检查均通过。`nsh test` 与 `nsh test --release` 各 10/10（原有 8 项加本实验 2 项）。两个入口均通过 `nsh build`，生成 QuickJS 字节码。

**边界**：这里只定义顶层数字 `let/const`、ASCII 名字、非负 u32 字面量、加减乘法（08C 新增二元减法 `sub`）、`View`、`Text` 插值、静态正文的 `Button` 及简单 `onPress`。这是 NSH 对这些标签的解释，不是官方 Marko 自带的原生后端。实验 01 的 `if/for`、动态属性、跨文件组件和完整 JS 没有接入这条 JSON 路径。没有修改 Marko、NSH 引擎或共享运行时，也不据此推断性能收益。
