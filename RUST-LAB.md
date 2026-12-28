# Starko Rust 编译实验手册（实验 01–16）

本手册记录 Starko 从手写教学解析器到完整 v5 编译器的全部实验推演（`v0.1.0`）：

- **第 1–5 节**：词法绑定、静态切片、作用域跨越与 NSH 宿主验证（[Counter.marko](Counter.marko)、[ControlFlow.marko](ControlFlow.marko)）
- **第 6–9 节**：Semantic IR、别名内联、DCE 剪枝与根级 Update Plan（实验 07–08C）
- **第 10–12 节**：统一官方 Marko AST 前端、动态组件生命周期与购物车（实验 09–11）
- **第 13–17 节**：Signal/编译/手写三组对照、按位掩码切片、v5 组件完备性、LIS Keyed 列表与 200 行规模基准（实验 12–16）
- **工程化收口**：统一入口 [starko.mjs](starko.mjs) 与发版记录 [CHANGELOG.md](CHANGELOG.md)

## 0. 实验 01：一次点击，为什么只更新一个标签？

先做一个预测：`Counter.marko` 里 `count` 出现于 `${count}` 和 `count++` 两处。点击一次，编译器要安排几个写入函数？用下面三条命令看答案。它们只打印结果，不会覆盖生成物。

```sh
cargo run -q -- --ast Counter.marko
cargo run -q -- --ir Counter.marko
cargo run -q -- --js Counter.marko
```

## 1. 解析：把嵌套关系写进树

`src/parser.rs` 直接消费字符串。`node` 识别起始标签，`children` 递归解析子标签并检查结束标签；`text` 在 `${` 前保留字面量和空格，遇到插值才交给 `expr`。`expr` 用优先级爬升把 `a + b * 2` 读成 `a + (b * 2)`，不是 `(a + b) * 2`。

`--ast` 中查找两个 `Read("count")`。第一个是 `Text` 的内容，第二个在 `Button` 事件中。从实验 09 起，手写解析器与官方 v4 把 `count++` 表示成 `Assignment(count, Increment(Read("count")))`。这个右值只计算新值，不做第二次赋值；后续证明是纯数值模板才简化为 `count + 1`。此时还没有 `scope[0]`。

## 2. 绑定与静态切片：先收集读取，再反过来查

`src/ir.rs` 的 `lower` 先解析声明，只给需要保留的值分配槽位。宿主表达式由 `bind` 将 `Expr<String>` 转为 `Expr<Slot>`；例如 `Read("count")` 变成 `Read(Slot { block: 0, index: 0 })`。未声明的名字和同一作用域内的重复声明都会报错。

`--ir` 是生成 JS 前的中间表示。留意这三处：

```text
count = scope[0] -> write0_0
write0_0: Text(2, ...) <- {Slot { block: 0, index: 0 }}
write0_1: Text(6, ...) <- {}
```

- `write0_0` 表示块 0 中的第 0 个写入点。`Text(2, ...)` 的 2 是槽号，不是 trace 中的原生 ID。
- `write0_1` 写按钮标题。它没有读取状态，只在挂载时运行。
- 点击事件也会读 `count`，但不是为了渲染。若把事件本身当成渲染依赖，状态一变就可能再次执行事件。`Op::Press` 只保留绑定后的动作，不把它的读取并入任何 writer。

`Block::affected` 反向查询“哪些 writer 读了这个槽位”，用于 `--ir` 和测试。08C 起 `UpdatePlan::build` 在 **Rust 编译时** 构造分组和反向索引，`src/emit.rs` 把单 writer 的直接路径固化为 `queue(scope, write0_0)`。运行时 `Set` 负责去重，不负责发现依赖。

## 3. 自己做一次修改，不动基准

先看 `src/tests.rs` 的 `reads_are_inverted_and_deduplicated_per_writer`。里面有两段文本 `${a} + ${a}` 和 `${a + b}`。预测：改 `a` 会执行两个 writer，改 `b` 只执行第二个；同一段里 `a` 出现两次也只有一个写入点。

```sh
cargo test reads_are_inverted
```

在这个测试的第一段文本里把第二个 `${a}` 改成 `${b}`，保持断言不变再运行。应该看到 `b` 的实际写入集合从 `[1]` 变为 `[0, 1]`。解释清楚原因后还原，或把它作为另一个测试保存。这一步不需要启动 NSH。

## 4. 让同一个问题跨越作用域

```sh
cargo run -q -- --ir ControlFlow.marko
cargo test shadowed_loop_parameter
```

沿着 `ControlFlow.marko` 的 `if(show) → for|item, i| → if(count === item)` 读：最内层判断既读取根块的 `count`，也读取当前行的 `item`。行自己的 `item` 不应该泄漏到根作用域；只有 `count` 是相对于行块的外部读取。`Program::region` 先编译子块，再把外部读取传回父块。这里的顺序就是一种自底向上的数据流分析。

生成物 `RustControlFlow.js` 里，行内 `scope[0][0][0]` 的前两次 `[0]` 分别回到外层 if 和根块，最后一次才读取根块的状态槽 0。`scope[1]` 则是当前行的值。`for` 按位置复用，回调在点击时从行槽取值，不捕获旧的 `item`。

## 5. 用宿主验证，分清两种成本

```sh
cargo run --offline
cargo test --offline
nsh test App.test.tsx --filter 'Rust:'
echo 'await app.press("+1")' | nsh test RustCounter.js --trace
nsh test App.test.tsx --filter 'Rust: for reuses' --trace
```

Rust 编译器不调用 Node，也不调用 JS 编译器。**它输出 JS，不是原生机器码**。两条编译路径共用 `nsh-marko-rt.js`，以便控制变量。`nsh test` 用相同断言跑两个后端；修改共享模板后要分别执行 `node compiler.mjs` 和 `cargo run`。

在 NSH 0.11.0 (02c8f4f)，点击 `+1` 从 0 到 1，宿主只收到一条 `Text`，但 `perf commit` 是 6 ops：保留了 Text 宿主，替换了原始文本子节点。换成 Rust 编译器不会自动增加 `nsh:rt` 的能力。`Swap` 则保留四个文本宿主 ID，改变四段文字；这证明了按位置复用，不代表按数据 key 移动。

## 6. 实验 07：先给声明编号，再建议存储方式

先看 [Marko 源码课 08、09](MARKO-STUDY.md)，再读 [Chain.marko](experiments/07-semantic-ir/Chain.marko) 和 [Timing.marko](experiments/07-semantic-ir/Timing.marko)。复用 04 的官方前端依赖；仓库里的 `*.syntax.json` 已生成，只运行 Rust 不需要 Node。直接传 `.marko` 依然是教学解析器，不认识这里的 `<const>` 语法。

```sh
D=experiments/07-semantic-ir
node "$D/build.mjs" --check
cargo run -q --locked --offline -- --ast "$D/Chain.syntax.json"
cargo run -q --locked --offline -- --semantic "$D/Chain.syntax.json"
cargo run -q --locked --offline -- --ir "$D/Chain.syntax.json"
cargo run -q --locked --offline -- --semantic "$D/Timing.syntax.json"
cargo test --locked --offline semantic::
```

**先预测：四条声明是否一定要存四个值？** `Chain` 的 `a=count; b=a*2; c=b+1` 最终只显示 `${c}`。`--semantic` 的实际输出：

```text
Binding #0 count: State canonical=#0 reads=[] sources=[#0] storage=Stored
Binding #1 a: Alias(#0) canonical=#0 reads=[#0] sources=[#0] storage=Shared
Binding #2 b: Derived canonical=#2 reads=[#1] sources=[#0] storage=Inline
Binding #3 c: Derived canonical=#3 reads=[#2] sources=[#0] storage=Inline
Text #0: reads=[#3] sources=[#0]
Event #0: write=#0 reads=[#0] read_from=[#0]
```

1. **正向解析名字和来源**（`src/semantic.rs:69,109`）。像 Babel 的 `getBinding` 一样，环境将名字映射到声明，而非存储地址。`Expr<String>` 变成 `Expr<BindingId>`；`#2` 表示 b 的身份，不是 `scope[2]`。先解析初值再登记声明，所以不能自引用或向前引用。`reads` 保留直接读取的顺序和重复次数，`sources` 用集合合并可能影响值的状态根。每个 `let` 保守地视为独立状态源，`let/y=x` 的 `x` 仅用于初始化；`const/y=x` 才是别名。这里没有完整复刻 Marko 的实际赋值筛选和恢复分析。
2. **分开收集文本和事件**（`src/semantic.rs:190`）。文本的动态片段合成一个写入点；事件只记录有序赋值和右侧读取，不给文本添加订阅。写入先按原声明检查只读性，不能借别名改写 `const`。
3. **反向判断存储**（`src/semantic.rs:238`）。从文本和事件出发，逆声明序只传播活跃计算的读取。无人使用的纯计算标 `Eliminated`，不会拖住上游。别名 `Shared` 把使用次数和事件保留需求传回目标。单次、非事件使用的派生值建议 `Inline`；其他活跃值保守标为 `Stored`，例如 `${b+b}` 不复制计算。`Shared` 只表示没有独立存储，最终归属也可能内联。只支持单一固定区域，数值计算限读变量、整数和 `+ - *`（官方 JSON 前端从 08C 起也支持二元减法），不分析分支、循环、数组或任意 JS 副作用。

**再预测：`count++` 后事件应该读谁？** `Timing` 同时声明 `alias=count`、`derived=count+0`，两者都有同一个 source。实际事件输出：

```text
Event #0: write=#0 reads=[#0] read_from=[#0]
Event #0: write=#3 reads=[#1] read_from=[#0]
Event #0: write=#4 reads=[#2] read_from=[#2]
```

`read_from` 是事件取值的 canonical 声明，不是变化来源。对照官方 DOM（改用 div/span/button、onClick），实测编译结果是 `$directSeen($scope, $scope.count)` 与 `$derivedSeen($scope, $scope.derived)`。派生值即使只被事件读一次，也不能在事件中直接重算。`Chain` 的官方 DOM 保留 `$a` 函数，但写入式已是 `$scope.count * 2 + 1`。

## 7. 实验 08A：别名共享槽位，但不共享写权限

旧后端把 `alias=count` 和 `derived=count+0` 都当作微任务里重算的值。给 [Timing](experiments/07-semantic-ir/Timing.marko) 加上原生断言，首次点击实际是 `1: 0, 0`，期望是 `1: 1, 0`。先看哪一个读取错了，再决定如何分配槽位。

`--semantic` 和 `--ir` / `--js` 在 08A 开始共用声明解析，08B 进一步共用存储分析。对声明初值，`try_substitute`（`src/parser.rs:50`）就像一个替换引用的 Babel visitor：先将名字解析为 `BindingId`，再按 `layout` 换成槽位读取或表达式。`src/ir.rs:136-179` 用声明编号索引 `layout`，但只把真正占槽的声明加入 `Program.bindings`。因此 `Timing` 的五条声明只占四个值槽：

| 声明 | canonical | 读取位置 | 允许通过这个名字写入 |
|---|---|---|---|
| `#0 count` | `#0` | `scope[0]` | 是 |
| `#1 alias` | `#0` | `scope[0]` | 否 |
| `#2 derived` | `#2` | `scope[1]` | 否 |
| `#3 directSeen` | `#3` | `scope[2]` | 是 |
| `#4 derivedSeen` | `#4` | `scope[3]` | 是 |

[Timing.js](experiments/07-semantic-ir/Timing.js) 第 67 行的事件体：

```js
set0(scope, (scope[0] + 1)); // 同步写 count，排队更新
set2(scope, scope[0]);       // alias 直接读 count，此时是 1
set3(scope, scope[1]);       // derived 读上次渲染的值，此时是 0
```

微任务随后才把 `derived` 更新为 1。若再写 `const/another=derived`，它也应读 `scope[1]`，不能沿 `sources` 回溯到 `scope[0]`。反过来，`alias++` 虽然能找到 `count` 的槽，却不是合法写入：事件目标按原声明的 `writable` 检查（`src/ir.rs:227`）。

```sh
D=experiments/07-semantic-ir
cargo run -q --locked --offline -- --ir "$D/Timing.syntax.json"
cargo test --locked --offline alias
nsh test "$D/Native.test.tsx" --release --trace
```

NSH 实测 `Timing` 为 `0: 0, 0 → 1: 1, 0 → 2: 2, 1 → 3: 3, 2`，`Chain` 为 `1 → 3 → 5 → 7`。两个入口各自的 Text 宿主 ID 始终为 4，每次点击 1 个 mount item、6 个引擎 ops。含节点和脏标记在内，`Timing` 从 16 槽降到 15，`Chain` 从 13 降到 12。08A 当时仍为 `b`、`c` 分配槽位。下面单独验证去掉它们之后，值、更新时机和生成代码是否正确。

## 8. 实验 08B：一条声明消失，计算去了哪里？

对照 [Marko 源码课 08](MARKO-STUDY.md) 的 `pruneBinding` 和 `isInlinedValue`。两种优化都可能让 `scope` 里少一个值，但解决的问题不同：**剪枝**删除已经没人需要的纯计算；**内联**保留计算，把它移到唯一使用处。

先读 [Pruned.marko](experiments/07-semantic-ir/Pruned.marko)，猜 `doubled` 要算几次。它在 `dead=doubled+unused` 和 `alias=doubled` 里各出现一次。若仅数 Babel 的 `referencePaths.length`，会以为不能内联。但 `alsoDead=dead*3` 没有消费者，删掉它之后 `dead` 也没有消费者了。最终只有 `${alias + 1}` 需要 `doubled`。

1. **正向验证。** 声明只能引用之前的名字。先解析所有初值，检查文本、事件和写目标；即使把 `dead` 里的 `unused` 改成未声明的 `missing`，仍要报错。
2. **逆向找活跃值**（`src/semantic.rs:238`）。以宿主读取、事件读写为起点，按声明逆序传播。没有活跃使用的纯初值不再为其输入增加读取次数。上例 `unused`、`dead`、`alsoDead` 为 `Eliminated`，`alias` 为 `Shared`，`doubled` 为 `Inline`。这里的活跃性只针对无环声明依赖，不是任意控制流图上的数据流分析。
3. **正向替换**（`src/ir.rs:20-51,136-179`）。`Access` 可以是槽位，也可以是表达式及其物理读取集合。后者只有一次活跃使用，逐层移交给下游。和 Babel 的 `path.replaceWith(...)` 类似，替换的是表达式树，不是字符串。不能只替换算式：writer 必须同时接手对 `count` 的依赖，否则初次显示正确，点击后却不更新。

[Chain.js](experiments/07-semantic-ir/Chain.js) 与 [Pruned.js](experiments/07-semantic-ir/Pruned.js) 最终都与 [Direct.marko](experiments/07-semantic-ir/Direct.marko) 的直写版生成同一段代码：

```js
function set0(scope, value) { // count
  if (Object.is(scope[0], value)) return;
  scope[0] = value;
  queue(scope, write0_0);
}

function write0_0(scope) {
  writeText(scope, 2, "" + ((scope[0] * 2) + 1));
}
```

`Chain` 从 12 槽降至 9 槽：拿掉 `b`、`c` 和一个脏标志。没有存储的派生值，不再需要 `update0`，但仍用微任务合并 writer。三个入口生成的 JS 逐字节相同（1054 B），release bundle.js 也相同（1052 B），QuickJS 字节码也相同（1420 B）。[体积基准](benchmarks/README.md) 记录了 08B 前后的数字，不代表执行耗时或堆内存。

**三个不能盲目展开的例子：**

- [Timing](experiments/07-semantic-ir/Timing.marko)：事件只读一次 `derived`，但需要上次渲染的值。生成的 JS 与 08A 相同，首次点击仍为 `1: 1, 0`。同理 [Batch](experiments/04-official-ast-nsh/Batch.marko) 只内联 `total`，保留 `doubled`。
- [Shared](experiments/07-semantic-ir/Shared.marko)：`${step + step}` 的读取集合中只有一个 `step`，但表达式中有两次读取。`twice` 内联进 `step`，`step` 算一次、存一格、读两次。`initial` 只内联到 `let/snapshot` 的初始化，不形成更新依赖。NSH 连按三次：`6: 11 → 10: 11 → 14: 11 → 18: 11`。官方 Marko 在类似的重复读取中可以传函数参数，我们暂时用槽位。
- `<let/bad=(1).slice(0,1)>` 即使无人读取也可能抛错。只有整个静态区域都属于受支持的纯数值子集才做 08B；其他合法模板继续走原布局，不把数组、分支或列表当成纯数值计算。任意 JS 调用仍不属于本实验语法。

```sh
D=experiments/07-semantic-ir
node "$D/build.mjs" --check
cargo run -q --locked --offline -- --semantic "$D/Pruned.syntax.json"
cargo run -q --locked --offline -- --ir "$D/Pruned.syntax.json"
cargo run -q --locked --offline -- --ir "$D/Shared.syntax.json"
nsh test "$D/Native.test.tsx" --release --trace
node benchmarks/release-sizes.mjs
```

## 9. 实验 08C：从“谁读取了这个值”到“应该排队哪些工作”

先看 [Marko 源码课 09](MARKO-STUDY.md) 的交集探针。假设在 Babel visitor 里已经找出每个表达式的引用：先前我们只把读取关系反过来，给每个 setter 列出受影响的 writer。现在多问一个问题：**哪些 writer 的执行条件完全相同？**

```sh
D=experiments/08-update-plan
node "$D/build.mjs" --check
cargo run -q --locked --offline -- --semantic "$D/Intersection.syntax.json"
cargo run -q --locked --offline -- --ir "$D/Intersection.syntax.json"
cargo run -q --locked --offline -- --plan "$D/Intersection.syntax.json"
cargo run -q --locked --offline -- --plan "$D/Retained.syntax.json"
cargo test --locked --offline update_plan
node "$D/observe.mjs"
nsh test "$D/Native.test.tsx" --release --trace
```

### 直接排队：触发条件相同，不等于表达式相同

[Intersection.marko](experiments/08-update-plan/Intersection.marko) 第一段文本读 `sum`，第二段读 `b - a`。`sum=left+b` 被内联，`left` 是 `a` 的别名。到 `--ir` 时，两段的读取集合都是 `{scope[0], scope[1]}`，和读取的先后顺序无关。`--plan` 输出：

```text
root: direct
  set0 (a) -> group0
  set1 (b) -> group0
  group0 [a, b] -> write0_0, write0_1
```

`src/update.rs:27` 使用排序去重后的 `BTreeSet<Slot>` 作为键。组号取决于首次遇到该组的顺序。`{a}` 和 `{a,b}` 不相等，不合并；静态标题没有动态读取，不排队。输入到组的映射是编译期的反向索引。`src/emit.rs:88` 将它输出为直接调用：两个 setter 都执行 `queue(scope, group0_0)`，组内依次调用两个 writer；只有一个 writer 的组直接排它自己。运行时不创建分组表。首次挂载必须等对应节点创建后才可以写入，仍按原模板逐个调用 writer。

用 [observe.mjs](experiments/08-update-plan/observe.mjs) 在 Node 内存里给原队列和 `writeText` 加计数，宿主由桩替代。最后两列来自**另一次**真实 NSH release trace，按顺序点击：

| 操作 | 请求 / 入队 / 回调 | `writeText` 次数 | 和 / 差 | mount items | ops |
|---|---|---:|---|---:|---:|
| Batch（分组前，独立初始实例） | 6 / 2 / 2 | 2 | 14 / 8 | 2 | 12 |
| Batch：`b++; a++; a++` | 3 / 1 / 1 | 2 | 14 / 8 | 2 | 12 |
| Both：`b++; a++` | 2 / 1 / 1 | 2 | 16 / 8 | 1 | 6 |
| A：`a++` | 1 / 1 / 1 | 2 | 17 / 7 | 2 | 12 |
| B：`b++` | 1 / 1 / 1 | 2 | 18 / 8 | 2 | 12 |

`Both` 的差仍是 8，所以两次调用只产生一次宿主文本变更。A、B 则表明组的条件是任一输入变化，不是等待两者都改变。分组减少了队列工作，但增加了一层调用：Intersection 的 release 字节码从 2425 B 增至 2455 B，未证明耗时减少。

### 有序更新：不能绕过派生值的相等检查

[Retained.marko](experiments/08-update-plan/Retained.marko) 的事件还要读 `sum`，所以它必须保留。`--plan` 的关键三行：

```text
  derive sum <- [a, b]
  group0 [sum] -> write0_0, write0_2
  group1 [seen] -> write0_1
```

`Route::Flush` 表示 setter 同步写状态、设置脏标志、排队同一个 `update0`。先按声明序计算派生值，然后在 `if (changed2)` 下调用两个读 `sum` 的 writer。这里已有调度入口，不再额外排队组函数。第一次 Batch 后 `Sum: 14, Seen: 11, Double: 28`。接着 Balance 让 `b` 加一、`a` 减一、`seen` 读取旧和：两个输入都变了，但和仍为 14。JS 探针只调用了 `Seen: 14` 的 `writeText`，NSH 也只改了 ID 8。若用最终来源 `{a,b}` 直接代替 `{sum}`，就失去了这次跳过整组的机会。

**边界**：只为单个纯数值静态根合并相同读取集合。组内保持模板顺序，组间按首次出现排序，有序路径的非相邻 writer 因此可能重排：Retained 首次 Batch 的宿主 ID 顺序从 `4,8,12` 变为 `4,12,8`，最终文本和节点位置不变。不能把这个规则推广到有副作用的计算、结构变化或不同生存期的区域。分支、列表仍保留原来的区域传播和行内更新；`--plan` 展示的是根调度，不是每个子块的执行跟踪。

## 10. 实验 09：同一份模板，两种前端，一个后端

新模板首选 `node official.mjs`。它读官方 Source AST，用实验 05 的收集器保留模块边界，生成 v4 JSON，通过标准输入交给 Rust。`cargo run -- --ast 文件.marko` 仍走教学解析器。二者从 Rust `Template` 开始共用后端。

```sh
D=experiments/09-control-flow
node official.mjs --syntax "$D/Mixed.marko"   # 语法 JSON，仍有 instance、params、source
node official.mjs --ast "$D/Mixed.marko"      # Rust 展开后的 AST
node official.mjs --ir "$D/Mixed.marko"       # 物理槽位、块与捕获
node official.mjs --plan "$D/Mixed.marko"     # 根调度
node official.mjs --js "$D/Mixed.marko" ../../nsh-marko-rt.js
node "$D/build.mjs" --check
nsh test App.test.tsx --release --filter 'Official: for reuses' --trace
nsh test "$D/Native.test.tsx" --release
```

**先追同名的两个 `items`。** [Mixed.marko](experiments/09-control-flow/Mixed.marko) 故意写成 `<for|items, i| of=items>`。`src/official/instantiate.rs:240` 先在外层解析 `source`，再扩展子环境；`src/ir.rs:267` 把行参数绑定到子块只读槽，但源表达式使用外层 `env`。同一个词在 `of` 指根数组，在按钮里指当前项。参数即使碰巧与静态实例生成的 `local0_n` 同名，也不能捕获原本指向组件局部声明的引用，见 `cargo test --offline v4_loop_inside`。

**再追四个块。** 根块有 39 槽；块 1 是外层条件，块 2 是复用的行模板，块 3 是选中条件。`Mixed.js:172` 的 `scope[0][0]` 从块 1 取根数组；`:191` 的标题读根 `prefix` 和行的 `[1]`、`[2]`。`:203` 的 `set3(scope[0][0], scope[1])` 从行回到根，写入点击时的当前项。`:227` 在选中分支取上一级行的 item 和三级外的 size。根 `selected` 在槽 3，固定组件的 `local0_selected` 在槽 6；关闭分支时组件仍在外面，不能用这个实验声称支持动态组件销毁。

**检查计划与时序。** `rows` 是 `items` 的只读别名；`size ← items`、`next ← size` 由 `update0` 顺序计算。点击 `Add 3` 先同步改前缀、用上次渲染的 `next` 追加，再刷新到 `Add 4`。动态区域不做 08B 剪枝和 08C 合组；`--semantic` 仍是严格的纯数值检查，查看动态绑定用 `--ir`。按钮正文和 Text 共用片段序列，避免把 `${a}${b}` 误加成数字。字符串使 `++` 的早期脱糖不再安全：`"2" + 1` 是 `"21"`，但自增应得 `3`。在不含 BigInt 的本子集，非纯数值模板用 `+scope[i] + 1`；`tags/counter-card.marko` 从字符串 `"0"` 起步，原生断言一次点击为 `A: 1` 而非 `A: 01`。旧 v1–v3 仍只允许数值状态。

**验证的层次。** 相同 runtime 路径下，官方与教学前端的 Counter、ControlFlow 各自生成相同 JS（1174、5568 B），v4 重编实验 04–08 的 15 个入口也逐字节匹配。`App.test.tsx` 对 JS 基线、教学 Rust 和官方 Rust 复用同一组断言。NSH 0.11.0 release trace 中，`Swap` 前后 ID 48、54、62、68 保持不变，文本从 `0: 1 / Pick 1 / 1: 2 / Pick 2` 变成 `0: 2 / Pick 2 / 1: 1 / Pick 1`，4 mount items、24 ops。再点 `Pick 2` 得到 `Count: 2`。这是位置复用，不是 keyed diff，也不是速度比较。

**范围。** v4 支持单一宿主根、静态 class（View、Text，以及可省略的按钮 `class`，缺省仍是 `rounded-lg bg-primary px-5 py-3`）、按钮 title 表达式或正文插值、`if`、数组 `for`（一或两个参数）、布尔/字符串/无符号整数、数组展开、`!`、`+ - * %`、严格相等和大小比较、`.length`、两个 i32 常量参数的 `.slice`。NSH 内置 shadcn 风格 token（`bg-muted`、`text-muted-foreground`、`bg-primary` 等），样式类只是静态字符串，编译器不解析其含义。赋值替换数组，不跟踪原地突变。只在固定位置允许原有两类组件。不是通用类型检查器；例如 `of` 的实际结果是否为数组仍由运行时检查。没有任意 JS、动态组件、keyed、else 或局部区域声明。

## 11. 实验 10：动态组件生命周期

先跑 `node official.mjs --ir experiments/10-dynamic-components/Lifecycle.marko`。同一个 `counter-card` 定义在同一份模板里出现三次，编译器给了两种存储策略：

```text
local set1_3 (selected) in block 1     ← if 分支里的实例 A
local set1_12 (selected) in block 1    ← if 分支里的实例 B
local0_selected = scope[2] -> write0_6 ← 根部固定实例 Fixed（v3 静态展开）
```

**策略由调用点生命周期决定，不由组件定义决定。** 固定调用点仍走实验 06 的 alpha 重命名进根槽（这是 04–08 生成物逐字节不变的来源）；动态调用点在 `src/official/instantiate.rs` 生成 `Node::Component(声明, 根节点)`，由 `src/ir.rs` 把声明分配进所在 Block 的行作用域。组件环境依旧私有：外层名字在动态实例里同样解析不到。

**状态的三件事。** `create1` 先执行 `scope[3] = 0; // selected`（`Op::Define`）再建节点；A、B 两个实例同名声明各占一段槽位（3 与 12）。事件闭包直接调行作用域：`set1_3(scope, (+scope[3] + 1))`——不需要像根状态那样 `scope[0][0]` 回溯。`drop1` 丢弃节点后 `scope.length = 0`，状态随行销毁；分支重开时 `create1` 重新执行，状态归零。原生断言：A 加到 2、B 到 1、Fixed 到 1，Toggle 关闭再打开后 A、B 回到 0 而 Fixed 仍是 1。

**过期更新为什么不可能到这里。** 行内 setter 只会被自己行里的事件排队；事件在宏任务里同步执行、微任务在同一任务末尾冲刷，任何后续事件（比如关闭分支）都排在冲刷之后。与官方 Marko 对照：`dom/queue.ts:206` 在运行时用 Generation 校验过期任务，`dom/scope.ts:64-110` 的 destroy 清分支与订阅，`dom/control-flow.ts:488,526` 切换分支。我们用「只能在存活行上排队」的结构保证替代了运行时代数校验——证明负担移到编译期，灵活度换来限制：动态实例里暂不支持 `const`（派生值的 `update0` 仍是根级机制），报 `const needs a fixed lifetime`。

**每行独立实例。** `Rows.marko` 在 `<for>` 行里放同一组件：每行一段独立槽位。注意语义：列表按位置复用，组件状态属于**位置**不属于数据——Swap 数据后行标签交换，卡片计数留在原位（原生断言 `2, Card: 1 / 1, Card: 0`）。keyed 复用时这条语义必须重新设计。同名按钮用 `app.press("Card+1 >> nth=0")` 选择。

**边界。** 动态实例要求 v4、静态字符串 title、只含 `let` 声明；转发 `<call>` 仍拒绝动态位置。`--plan` 只描述根调度；行内调度是编译期反查（`Block::affected`），setter 直接排队该块读取此槽的 writer。`--semantic` 对含 `Node::Component` 的模板报静态区域错误，动态绑定看 `--ir`。

## 12. 实验 11：购物车——对象、聚合与每行 props

`experiments/11-shopping-cart/Cart.marko` 是第一个「真实应用」验收：对象数组、每行组件、派生总额、增删、空态，全部走官方 AST → Rust → NSH。为它补齐的表达式语义（均限 v4）：

- **对象字面量与对象展开**：`{ name: "键盘", price: 399, qty: 1 }`、`{ ...items[i], qty: items[i].qty + 1 }`。
- **属性与索引**：`item.price`、`items[i]`；`.slice` 的两个边界从常量放宽为表达式。
- **聚合**：`sum(items, item => item.price * item.qty)`。lambda 参数在表达式内遮蔽外层名字：前端把参数读取规范化成 `local` 节点，`try_substitute` 对它直通不替换——这是函数作用域在表达式语言里的微缩版。发射为 `(items).reduce((__acc, item) => __acc + (...), 0)`（注意 reduce 第一个参数是累加器，这里踩过一次真实的坑）。
- **动态 props**：`<cart-item item=item/>`。组件内的 `input.item` 链在展开时改写为 `Read("__input")`。

**props 是每行的派生槽。** `--ir` 可见：`__input` 槽在 create 里按调用点表达式求值（`Op::Define`，绑定发生在**调用者环境**，先于组件私有环境接管），其读取计入行的 captures；`update` 函数第一行刷新它——`scope[4] = scope[1];`——再跑 writer。于是不可变更新获得一个免费的优化：替换数组时，引用未变的行连 update 都不进，只有真正新建对象的行刷新 props。负数没有字面量：`-1` 脱糖为 `0 - 1`，教学路径同样处理。

**事件更新 = 重建。** 没有 in-place 变更追踪，改一件商品的数量是重建整个数组：`items = [...items.slice(0, i), { ...items[i], qty: items[i].qty + 1 }, ...items.slice(i + 1, items.length)]`。`--plan` 显示根调度：`derive total/count <- [items]`，四个 writer 组分别以 `items`、派生值 `count`、`total` 为门控——08C 的有序更新路径第一次在真实应用里工作。空车时 `sum` 折叠为 `0`。

**边界。** `input` 在成员位置是保留字（`input.x` 永远指组件输入，不查绑定）；对象键必须是简单标识符；箭头必须是单参表达式体；`local` 只在 sum 体内合法；`item` prop 只在动态调用点合法，静态调用点仍要静态 title。对象仍是黑盒：编译器不追踪单个字段的读写，改动一行只能换掉整个对象引用。Release 体积 `Cart 4721 B JS / 5362 B bytecode`。

## 13. 实验 12：三组对照——Signal、编译、手写

`experiments/12-comparison/`。A 组 `SignalCart.tsx` 是 NSH 官方 TSX 惯用写法（`signal`/`computed`/全局 `If`/`Each`，`key="index"` 对齐 B 的位置复用语义），仅存在于本对照目录——实验室自身的运行时与生成物依旧不使用响应式原语。C 组 `CartHand.js` 手写静态更新，复用同一份共享运行时原语。`workload.test.tsx` 先断言三组在 8 步交互中每步渲染文本完全一致，再记录确定性工作量。

**数字见 `analysis.md`。** 三个核心读数：数值细粒度更新 Signal 3 ops vs 静态两组 18 ops——差距来自 `nsh:rt` 没有静态 `setText`（每变化文本 6 ops 替换 raw text），是引擎边界而非调度差异，commits 三组完全相同；结构变化三组同量级，编译版比手写多 9–20 ops（编译税：`update0`、独立 writer、`__input` 槽、`Object.is` 守卫），数量更新编译与手写完全一致；体积排序相反（Signal 2587 < 手写 3479 < 编译 4721 B），响应式机制在引擎里、编译结构在 bundle 里。

**结论的边界。** workCounts 是确定性工作量，不是耗时/内存/GC；未测大规模列表；A 组只代表一种惯用写法。本基准不能支撑「静态编译更快」的说法——它支撑的是：行为等价前提下，编译产物的更新路径编译期完全确定、可解释（`--plan`）、无运行时图构建，代价是可量化的 ops 税与体积税。

## 14. 实验 13：区域内细粒度更新与降低编译税

`experiments/13-region-slicing/` 解决了下方曾留下的问题：外层状态变化时，捕获它的区域内部不再无差别重跑全部行内 writer；同时消减了静态文本、空 `update` 和非逃逸宿主槽位的编译税。

- **静态位掩码切片**：`reconcile` 末参从布尔改为整数 `dirty = 0`，在每行合并为 `(dirty << 1) | (changed ? 1 : 0)`（bit 0 为行 `item`，bit `1..=30` 对应子块 `captures`）。Direct 模式在父块分配 `dirty_slot`，setter 用 `|=` 置位、writer 读后清零；Ordered 模式直接由 `update0` 把 `changed{i}` 拼成掩码传入。只读 `index` 或组件局部 `let` 的项掩码为 0，从父级 `update{id}` 剔除；全掩码等于 `possible_bits(id)` 时省略 `if` 守卫；空 `update` 省略函数并传 `null`。超过 30 个捕获时安全回退到粗粒度 `update(scope)`。
- **降低编译税**：无动态读取的 `<Text>` 与静态按钮标题改为 `Op::StaticText`，直接 `insert(host, text(...))`，省去 writer 与 3 个槽位；不逃逸到 `drop` 的宿主节点改为局部 `const v{t}`（`NodeRef::Local`）；按块引用裁剪 `nsh:rt` / 运行时导入并去掉多余 `"" + `。`Cart.js` release 体积从 4709 B 降至 4391 B。
- **观测验证**：`node experiments/13-region-slicing/observe.mjs` 验证 `RustControlFlow.js` 点 `+2` 时仅调用 `Count: 2` 的 `writeText`，`Add` 时已有行 `update2` 为 0 次；`Mixed.js` 点 `Pick 1 (0)` 跳过行内按钮文本；`Slice.js` 点 `Tax+1` 仅更新含税价格、`Select 1` 为 0 次 `writeText`、`Edit 0` 仅更新第 0 行并保留局部 `赞 1`。

## 15. 实验 14：完备动态组件能力（syntax v5）

`experiments/14-components/` 引入 syntax v5（向后兼容 v1–v4，所有 15 个早期入口在 v5 下仍逐字节一致），把实验 11 的购物车拆分为根状态 + `<cart-item>`（动态行组件）+ `<cart-summary>`（固定根组件）：

- **`<else>` / `<else-if>`（`choose`）**：前端将相邻条件分支规约为 `branches`，IR 生成 `Op::SwitchRegion` + `Target::Switch`，共享一个 `region` 锚点并按分支下标重映射外层位掩码。
- **多 props 与零闭包事件回调**：静态字面量 props 直接折叠进文本/表达式；动态 props 分配独立输入槽并按位掩码独立刷新（`discount` 变化只更新 `net`，不重跑 `name` 与 `price × qty`）。事件属性 `onX() { ... }`、`input.onX()`、`onPress=input.onX` 在调用者环境中预绑定后直接内联到 `onPress`，跨任意组件嵌套深度通过 `outer(depth - owner_depth)` 寻址。
- **动态组件局部 `const`**：依赖 `input` 的 `const`（如 `subtotal`、`net`）进入 `update{id}` 并做 `!Object.is` 门控；依赖局部 `let` 的 `const`（如 `touched = edits > 0`）生成每块独立 `flush{id}`。`nsh-marko-rt.js` 的 `flush()` 增加 `!scope.length` 守卫，确保同微任务内回调删行后不会访问已清空的 `scope`。

## 16. 实验 15：Keyed `<for by=...>` 与组件身份迁移

`experiments/15-keyed-list/` 补齐了 `<for|item, i| of=items by="id">` 与 `by=(item => key)`：

- **4 槽区域与动态 `index` 位掩码**：keyed `<for>` 在父块分配 4 槽（增加 `Map<key, row>`），行内位掩码为 bit 0 (`item`)、bit 1 (`index`)、bit `2..=30` (`captures`)。删行或前置插入时，`item` 未变的存活行只触发读 `index` 的 writer（`dirty & 2`），不重跑 `name` 或价格计算。
- **LIS 最小移动与 `move{id}` / `first{id}`**：`reconcileKeyed` 先校验无重复 key、清理失效行，再通过 $O(N \log N)$ 最长递增子序列（`lisIndices`）与倒序锚点推进，仅对非 LIS 的错位行调用生成的 `move{id}`（内部复用 NSH 单条 `insert(parent, node, before)` 搬移）。`Native.test.tsx` 与 `workload.test.tsx` 验证了组件局部 `edits` 随 `id` 迁移，且 `Swap`（5 mountItems / 1 layout）与 `Reverse`（6 mountItems / 1 layout）的宿主提交项与 NSH `Each key={r => r.id}` 完全一致；`observe.mjs` 额外验证了 200 行 `SwapEnds` 仅触发 2 次 `move` 与混合增删重排的最小移动。

## 17. 实验 16：200 行规模基准与真实耗时/GC 对比

`experiments/16-scale-benchmark/` 为 v5 补齐了纯表达式原语 `range(n)`、`map(arr, x => e)`、`filter(arr, x => e)` 与三元 `c ? a : b`，并在 200 行带局部状态（`edits`）的 keyed 列表上对 `Signal200.tsx` 与 `Scale200.js` 做了行为等价断言、确定性 `workCounts` 以及 5 次 `--release --trace` 真实微秒耗时与 GC 测量（`node experiments/16-scale-benchmark/bench.mjs`）：

- **首帧与 GC**：Starko 首帧总耗时 `14168 µs` vs Signal `22499 µs`（**1.59×**），`gc` `575 µs` vs `2279 µs`（**3.96×**）。
- **常规交互与大批量变更**：尽管文本替换仍有 6× ops 边界，Starko 在 `+ row0`（75 vs 145 µs）、`EditMid`（42 vs 85 µs）、全表 200 行 `Tax+1`（805 vs 1062 µs）、`Filter on/off`（1805/5289 vs 3605/9780 µs）、`Clear`（1713 vs 5485 µs）与 `Rebuild`（7077 vs 14555 µs）上均明显更快——扁平 `scope` 与编译期静态调度省去了 200 行响应式图的构建与销毁开销。
- **LIS 消除 `SwapEnds` 退化**：在 `reconcileKeyed` 从单尾部跳过指针升级为 $O(N \log N)$ LIS 最小移动后，`SwapEnds`（首尾互换）从 `229 mountItems / 516 µs`（慢于 Signal `435 µs`）降至 **`32 mountItems / 166 µs`**（Signal `32 mountItems / 309 µs`，Starko 反超 **1.86×**）。

- **工程化入口（[starko.mjs](starko.mjs)）**：统一 CLI 已收口 `official.mjs` + Rust 后端，自动按需构建并缓存原生 `target/debug/starko` 二进制，支持 `build`（含 `--out`、`--out-dir`、`--emit-syntax`、`--watch`）、`check`、`inspect`、`dev`（监听 `.marko` 与 `tags/` 并桥接 `nsh dev`）和 `bundle`（桥接 `nsh build`）。`official.mjs` 保留为兼容包装。

## 手写解析器边界与后续问题

这是手写的教学子集，不是完整 Marko 或 JS 解析器。当前要求单个宿主根；`View`、`Text` 支持可选的双引号常量 class；Button 使用 `title=... onPress() { ... }` 的顺序。支持 ASCII 标识符、整数、布尔值、无转义的双引号字符串、数组、展开、`.length`、两个整数参数的 `.slice`、部分运算符和赋值。复合属性表达式加括号。`++` 用于数值计数器。遇到不支持的语法先补测试，不要把原文直接拼回 JS。

后续值得推进的方向：
1. **NSH 引擎原语边界**：在不改引擎的前提下，实验 12 与实验 15/16 均已证实单次文本更新的 6× ops 差值来自 `nsh:rt` 0.11 缺少静态 `setText` 导出。
