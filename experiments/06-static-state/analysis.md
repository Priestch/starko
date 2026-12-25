# 实验 06：同一个组件，两份局部状态，一个根数组

**需要两个独立的 `count`，不一定需要两个独立的组件对象。** 本实验在编译时能确定两个调用点，且卡片始终随根一起挂载和销毁。Rust 为它们分配不同的槽位，生成的入口、发布 JS 和发布字节码与手写展开版逐字节相同。没有删掉真正的 `View`、`Text` 或事件闭包。

## 从一个声明到两份存储

对照 [App.marko](App.marko)、[tags/counter-card.marko](tags/counter-card.marko) 和 [App.syntax.json](App.syntax.json)。官方 Marko 前端只读了一份 `counter-card` 定义：模块内有一条 `<let/count=0>`，根模板有两个调用点，分别传入字符串 `A` 和 `B`。按钮标题 `${input.title}+1` 让测试可按 `A+1`、`B+1` 精确点击，不依赖内部 ID。

如果把两个子模板的 AST 直接拼在一起，`count` 会重复声明。只改声明也不够：`count++` 脱糖后既有赋值目标，又有右侧读取。把错误的一边留给父组件，点击可能会改错状态。

这和 Babel 的 `scope.rename` 类似。区别在于这里的名字还没有变成普通 JS 变量，而是 `Expr::Read`、`Assignment.target` 等语法字段。在 [src/official/instantiate.rs](../../src/official/instantiate.rs) 中：

1. `Expansion::node` 为每个静态调用点建立新的编译期 `Lexical` 环境，**不从调用者复制名字**。`input.title` 来自实参，不是父层同名变量。
2. `declare` 先解析初始化表达式，再登记局部绑定。`count` 分别改名为 `local0_count`、`local1_count`。若父层占用了候选名，继续生成未使用的名字。调用点编号来自遍历次序，不用标题作 key。
3. `resolve` 在初始化式、文本、派生表达式、赋值左右两边查同一个映射。改名但不改变某一次读取或写入所指的声明，称为 **α 重命名**。`parts` 把 `input.title` 和相邻静态片段折叠成 `A: ` 等字面量。
4. 展开结束后，普通 `ir::lower` 再给名字分配槽位。`Lexical` 留在 Rust 编译期；分配的 JS 数组在每次 `App()` 挂载时创建，不是模块全局变量。这里的局部初值只包含受限的纯数值表达式，因此可以提前到根初始化。不可据此任意提前副作用。

实际 `--ir` 节选：

```text
local0_count = scope[0] -> write0_0
local1_count = scope[1] -> write0_2
block 0: 19 slots, captures {}
```

[App.js](App.js) 第 6–32 行有两个 setter 和四个文本 writer。按钮标题的 writer 只在挂载执行。第 34–37 行只分配一次数组；第 46–48、62–64 行的两个事件闭包分别调用 `set0` 与 `set1`。数组下标是存储地址，不是宿主 ID。

## 对照与反例

[Direct.marko](Direct.marko) 把两份状态和两棵卡片宿主树手工写在同一文件。它使用相同的展开名，让生成物中的注释也可比较。Node 24.21.0，`@marko/compiler` 5.46.0，`@marko/runtime-tags` 6.6.0，NSH 0.11.0（02c8f4f）。

| `cmp` 对比 | 组件版 | 手写展开版 | 结果 |
|---|---:|---:|---|
| Rust 入口 JS | 1,958 B | 1,958 B | 相同 |
| Release `bundle.js` | 1,487 B | 1,487 B | 相同 |
| Release `bundle.nshc` | 1,919 B | 1,919 B | 相同 |

调试 bundle 分别为 2,737 和 2,740 B，不在上述相等结论内。对照只说明此例没有比手写展开多出运行时组件管理代码，不代表比共享一个通用组件函数更小，或比 NSH 默认响应式方案更快。

[Native.test.tsx](Native.test.tsx) 交替点击，除文本内容还断言单次 `workCounts().mountItems` 增量为 1。第二次独立 `open` 从 0/0 开始，第一次仍是 2/1；两次 `open` 是不同无头应用，不是同一个 JS 环境的局部重挂载。

| 模板 | 按键顺序 | 每次唯一变化的宿主 ID（按顺序） | 最终值 |
|---|---|---|---|
| App、Direct 各自运行 | A、B、A | 6、18、6 | A=2，B=1 |
| [Shadow.marko](Shadow.marko) | B、Parent、A | 28、4、16 | Parent=8，A=1，B=1 |

Shadow 额外声明了父层 `count=7`，IR 的三个 `count` 分别落在 `[0]`、`[1]`、`[2]`。以上每次点击的 trace 都只有 1 条宿主 Text 更新，内部是 6 ops，仍使用原来的 raw text 替换方式。Rust 单测还覆盖相同标题、父层抢占候选名、局部派生值、禁止子组件读写父层自由变量、禁止父层猜测生成名以及只读 `const`。

## 为什么暂时拒绝 `<if>` 和 `<for>`？

对照官方 `packages/runtime-tags/src/__tests__/fixtures/destroy-child-state-with-parent-branch/`。该样例的 `counter` 位于条件分支里，`__snapshots__/dom.bundle.debug.js` 第 20–37 行将子组件初始化放在分支路径下。假设 A 加到 2 后被移除再创建，若把它的 `count` 无条件放在永不重置的根槽里，旧值就会泄漏给新实例。独立词法环境和状态的生存期是两件事。

本实验 v3 只接入根模板中固定数量、静态字符串 `title` 的组件调用，允许静态宿主嵌套和局部数字 `let/const`，不处理子组件再调用组件、动态标题、分支或列表。v2 的 `value` 纯透传规则单独保留；两种接口尚未混用。未修改 NSH 引擎或共享运行时。

## 复现（项目根目录）

```sh
D=experiments/06-static-state
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts  # 已安装可跳过
node "$D/build.mjs"  # Cargo 离线构建需要已缓存的锁定依赖
node "$D/build.mjs" --check
node --test "$D/frontend.test.mjs"
cargo run -q --offline -- --ast "$D/App.syntax.json"
cargo run -q --offline -- --ir "$D/Shadow.syntax.json"
cargo test --offline static_instances
nsh test "$D/Native.test.tsx" --trace
cmp "$D/App.js" "$D/Direct.js"
out=$(mktemp -d .nsh/static-state-XXXXX)
nsh build --release "$D/App.js" -o "$out/App"
nsh build --release "$D/Direct.js" -o "$out/Direct"
cmp "$out/App/bundle.js" "$out/Direct/bundle.js"
cmp "$out/App/bundle.nshc" "$out/Direct/bundle.nshc"
```

实验 04–06 前端共 6/6，三版生成物一致性检查通过；Rust 13/13，格式、Clippy、NSH 类型检查通过；NSH Debug 和 Release 各 16/16。
