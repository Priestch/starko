# 实验 05：五层组件能否编译成一次直写？

**能，前提是整条链都能证明只做恒等传递。** 对这组模板，Rust 生成的 JS、NSH Release bundle 和 QuickJS 发布字节码都与手写一层 `Text` 的对照组逐字节相同。组件名和跨文件调用留在编译输入里，没有进入运行时。不是由打包器碰巧内联的：打包前已经一致。

## 控制变量

- [App.marko](App.marko)：`count` 从根传入 `level-one → level-two → level-three → level-four → leaf-value`。用 `cmp` 确认四个中间文件和[实验 03](../03-props-forwarding/analysis.md) 完全相同。叶子将 `<output>` 换为 `<Text>`，根用 NSH 的 `View` 和 `Button`。
- [Direct.marko](Direct.marko)：只把 `<level-one value=count/>` 换成 `<Text>${count}</Text>`，按钮顺序和状态声明都不变。这个同后端对照可以隔离“透传本身多生成了多少代码”。
- [Pair.marko](Pair.marko)：同一组定义在两个位置分别读 `a` 和 `b`。如果消除组件时错误地共用叶子存储，两个按钮就会写到同一个地方。

| 对比层次 | 五层版 | 直写版 | 检查方式 |
|---|---:|---:|---|
| Rust 输出的入口 JS | 1,042 B | 1,042 B | `cmp` 相同 |
| NSH Release `bundle.js` | 1,046 B | 1,046 B | `cmp` 相同 |
| NSH Release `bundle.nshc` | 1,416 B | 1,416 B | `cmp` 相同 |

环境：Node 24.21.0、`@marko/compiler` 5.46.0、`@marko/runtime-tags` 6.6.0、NSH 0.11.0（02c8f4f）。一致性结论只覆盖表中产物，调试打包大小分别为 1,912 和 1,915 B。与实验 03 的 Marko DOM 产物不能直接比较速度、内存或包大小。

## 从一次访问看懂优化发生在哪里

1. **提取调用而非替换源码。** [实验 04 的 frontend.mjs](../04-official-ast-nsh/frontend.mjs) 按上下文访问官方 source AST。根调用的 `value=count` 是 `Identifier`，记录为 `{"read":"count"}`。中间组件里的 `input.value` 是非计算 `MemberExpression`，记录为 `{"input":"value"}`。前者查词法环境，后者查形参，不是两个同名的自由变量。未传 imports 时仍输出实验 04 的 v1 语法树。
2. **收集定义。** [build.mjs](build.mjs) 的 `collect` 把可达的短横线标签映射到同目录下 `tags/<name>.marko`。遍历 Set 时发现新标签就加入，每个文件只解析一次。打开 [App.syntax.json](App.syntax.json) 第 35–99 行，五条边还在。这个规则是实验约定，不是 Marko 全部标签解析规则。
3. **按调用点替换。** [src/official.rs](../../src/official.rs) 的 `inline_call` 从当前调用的实参出发，逐层检查无局部声明、单一转发目标、唯一实参是 `input.value`，直到只有一个 `input.value` 插值的 `Text`。恒等映射复合后仍是恒等映射，因此可以直接构造 `Node::Text(None, [Read("count")])`。这是受限的跨模块内联和复制传播，不是通用的死代码删除器。`--ast` 显示的已经是替换后的教学 AST，而非原始 Marko AST。
4. **再做普通绑定。** `src/ir.rs` 的 `lower` 现在只看见直写的文本，`bind` 将名字替换为槽位；不必为透传层分配 scope，再反过来删除。单链 `--ir` 只有 `block 0: 9 slots` 和 `count = scope[0] -> write0_1`。看 [App.js](App.js) 第 6–18 行，setter 将 `write0_1` 排入微任务，后者读 `scope[0]` 并写文本槽 6。`write0_0` 是只在挂载时写入的按钮标题。

这里有两个不同的集合：Node 的 Set 按**定义**去重，Rust 的 `visited` 只在**一次调用路径内**检查循环。若把第二个集合也做成全局，Pair 的第二次合法使用就会被误判为循环。复用定义不等于复用节点。

## 双实例与原生 trace

`Pair.syntax.json` 有五个定义、两个根调用。Rust 仍只有一个块，17 个槽。`--ir` 给出 `a = scope[0] -> write0_1`、`b = scope[1] -> write0_3`。在 [Pair.js](Pair.js) 第 6–32 行，两个 writer 分别指向文本槽 7 和 14。槽位不是宿主 ID。

| 入口和按键 | 点击后发生变化的宿主 | mount items | 引擎 ops |
|---|---|---:|---:|
| App `+1` | ID 10：0 → 1 | 1 | 6 |
| Direct `+1` | ID 10：0 → 1 | 1 | 6 |
| Pair `A+1` | ID 10：0 → 1 | 1 | 6 |
| Pair `B+1` | ID 20：100 → 101 | 1 | 6 |
| Pair `A+1` | ID 10：1 → 2 | 1 | 6 |

三个入口分别 `open`，ID 只在各自实例内比较。以上点击没有额外宿主结构或布局变更。每次仍有 6 条内部操作，因为共享 `writeText` 会替换 raw text；这不是单条 `Op::SetText`。trace 证明的是宿主变化；没有转发函数的证据来自产物本身。

## 不满足条件时怎么办？

这个原型没有通用组件后端。遇到局部状态、额外属性或内容、包装元素、计算实参、错字段、缺失定义或循环引用会报错，而不是忽略行为或猜测等价。Rust 测试还用一层和两层链、同一输入对应多个叶子的例子排除了针对固定深度的特判。不能由此推断任意有生命周期或独立状态的组件边界都能删掉。

实验 03 的官方客户端 DOM 编译在实测中保留了四次转发和一个叶子写入、五个复用的子 scope；实验 05 只在更窄的语言范围内把透传消掉。两者都只改变一个可见文本，区别是到达该写入点前保留了什么。

## 复现（从项目根目录）

```sh
D=experiments/05-static-forwarding
npm ci --prefix experiments/04-official-ast-nsh --ignore-scripts  # 已安装可跳过
node "$D/build.mjs"                  # 需要已缓存 Cargo.lock 的 crates
node "$D/build.mjs" --check
node --test "$D/frontend.test.mjs"
cmp "$D/App.js" "$D/Direct.js"
cargo run -q --locked --offline -- --ast "$D/App.syntax.json"
cargo run -q --locked --offline -- --ir "$D/Pair.syntax.json"
cargo test --locked --offline
nsh test "$D/Native.test.tsx" --trace
nsh test --release
out=$(mktemp -d .nsh/forwarding-XXXXX)
nsh build --release "$D/App.js" -o "$out/App"
nsh build --release "$D/Direct.js" -o "$out/Direct"
cmp "$out/App/bundle.js" "$out/Direct/bundle.js"
cmp "$out/App/bundle.nshc" "$out/Direct/bundle.nshc"
```

本次实验 04 和 05 前端各 2 项、生成物一致性、Rust 11 项、格式、Clippy、NSH 类型检查通过；NSH Debug 和 Release 各 13/13，含本实验三个入口。
