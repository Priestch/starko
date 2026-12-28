# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## 实验边界

这是独立的 NSH 应用。JS 编译器保留为基线；第二阶段用 Rust 实现可单独运行的编译器，同时学习编译原理。先对照 `MARKO-STUDY.md` 中的 Marko 官方源码与快照，再用 `RUST-LAB.md` 中的实际模板、中间输出和测试解释实验决策。目前不改 `~/Enter/nsh` 的 Rust 引擎。运行时代码和生成物不使用 `signal`、`memo`、`computed`、`effect`、`bindProp`，也不要给 `insert` 传函数：NSH 会为动态子项创建 render effect。`mount` 只负责把组件接入宿主。

## 在项目根目录执行

```sh
npm ci                                    # 首次安装或 lockfile 变化后；依赖只用于编译
node compiler.mjs                         # 生成 JS 基线 App.js 和 ControlFlow.js
cargo run --offline                       # 独立生成 RustCounter.js 和 RustControlFlow.js
cargo run -q -- --ir Counter.marko        # --ast 语法树；--semantic 语义分析；--ir 槽位；--js 产物
cargo test --offline                      # 包含生成物和源码一致性检查，改模板后先生成
cargo test reads_are_inverted             # 单个 Rust 测试
cargo fmt --check && cargo clippy --all-targets -- -D warnings
nsh check App.tsx                         # TS/TSX 类型检查，不验证 .marko 或生成的 JS
nsh build App.tsx                         # QuickJS bundle/字节码，默认写入 .nsh/out
nsh dev App.tsx                           # 本机开发宿主；不会自动编译 .marko
nsh test                                  # 无头测试，发现 *.test.ts(x)
nsh test App.test.tsx --filter 'Rust: counter updates'  # 指定后端，单个用例
nsh test --release                        # 三条路径共用同一份交互断言
echo 'await app.press("+1")' | nsh test App.tsx --trace
nsh test App.test.tsx --filter 'for reuses' --trace
```

JS 没有单独配置 lint。`node --check compiler.mjs`、`node --check template.mjs`、`node --check nsh-marko-rt.js` 只检查语法。`nsh test App.tsx` 是从 stdin 读取交互步骤，不是跑测试文件。`.nsh/` 里的类型和构建产物由 CLI 管理。

## 统一 CLI（starko.mjs）

```sh
node starko.mjs --version
node starko.mjs build <path...> [-o file | --out-dir dir] [--emit-syntax] [--check] [-w|--watch]
node starko.mjs check <path...> [--emit-syntax]
node starko.mjs inspect <syntax|ast|semantic|ir|plan|js> <file.marko> [--runtime path] [--version 4|5]
node starko.mjs dev <file.marko> [-- ...nshArgs]
node starko.mjs bundle <file.marko> [-- ...nshArgs]
```

`starko.mjs` 自动检测 `Cargo.toml`/`Cargo.lock`/`src/**/*.rs` 的 mtime 并缓存原生 `target/debug/starko` 二进制（可通过 `STARKO_BIN` 覆盖），目录扫描自动跳过 `tags/` 组件目录并计算相对 `nsh-marko-rt.js` 导入路径；`official.mjs` 委托给 `starko.mjs` 保持接口兼容。CLI 单测见 `starko.test.mjs`，快捷脚本见 `package.json`（`npm run check:rust`、`check:frontend`、`check:builds`、`test`），版本记录见 `CHANGELOG.md`。

## 实验 04：官方 Marko 前端 + Rust 后端

```sh
D=experiments/04-official-ast-nsh
npm ci --prefix "$D" --ignore-scripts     # 独立的编译依赖；Cargo 离线构建需先缓存锁定依赖
node "$D/build.mjs"                       # 从 App.marko 和 Batch.marko 生成同目录的 JSON 与 JS
npm test --prefix "$D"                    # 前端单测 + 两阶段生成物一致性
cargo run -q --offline -- --ir "$D/App.syntax.json"
nsh test "$D/Native.test.tsx" --filter 'reverse-order' --trace
```

`frontend.mjs` 只消费官方 source AST；Rust 直接读 `.marko` 仍走教学解析器，读 `.syntax.json` 才走 `src/official.rs`。`App` 的 `doubled` 内联到文本，08C 后 setter 只排队一个包含两个 writer 的组。`Batch` 的 `doubled` 被事件读取，仍由 `update0` 在微任务中先算，再由 writer 算 `total`。语法范围、验证结果见实验目录的 `analysis.md`。不要把该目录的 `App.js` 与根目录 JS 基线混用。

## 实验 05：静态组件透传

复用实验 04 的前端依赖。`D=experiments/05-static-forwarding` 后运行 `node "$D/build.mjs"` 生成三个入口；`node "$D/build.mjs" --check` 校验 JSON 和 JS，并比较五层版与直写版。`node --test "$D/frontend.test.mjs"` 验证输入仍保留模块边界，`nsh test "$D/Native.test.tsx" --trace` 看双实例隔离。v2 JSON 的 `modules` 由 `build.mjs` 收集；`src/official.rs` 的 `inline_call` 按调用点验证并展开纯 `input.value` 链，`--ast` 展示的是展开后结果。不支持的组件应拒绝编译，不静默丢掉局部状态或内容。

## 实验 06：静态有状态组件

`D=experiments/06-static-state`，沿用实验 04 依赖及 05 的 `build.mjs`、`--check`、前端与原生测试命令（在 06 目录对应脚本上运行）。v3 专门处理固定调用点的静态字符串 `title`。`src/official/instantiate.rs` 按实例重命名局部声明、初始化式、文本、事件读写，再交给普通 IR 分配根槽。不要把此规则套到分支或列表：这些调用点可能有独立的生存期。`Shadow.marko` 用于检查父子同名隔离。

## 实验 07 / 08A–B：语义 IR、别名、内联与剪枝

`D=experiments/07-semantic-ir`，沿用 04 的前端依赖。`node "$D/build.mjs" --check` 校验五组 JSON 和 JS，并断言 Chain、Pruned 与 Direct 的 JS 相同（去掉 `--check` 重新生成）。`node benchmarks/release-sizes.mjs` 对照 release JS 和字节码。`cargo run -q --locked --offline -- --semantic "$D/Pruned.syntax.json"` 看存储决策，换成 `--ir` 看实际槽位。`nsh test "$D/Native.test.tsx" --trace` 验证 Timing 首次点击为 `1: 1, 0`，Shared 的快照始终为 11。

`--semantic` 与后端共用 `semantic::plan`。单个静态区域的纯数值子集先校验声明和事件，再逆序传播活跃读取；`src/ir.rs` 跳过 `Eliminated`，把 `Inline` 表达式及读取集合移到使用处。别名转交原槽或一次性表达式，不继承写权限。事件读取的派生值要保留上次渲染结果，不能展开到事件里。数组、分支、循环等在 `--semantic` 下报错，普通后端保留原布局，不做 08B 优化。

## 实验 08C：Update Plan

`D=experiments/08-update-plan`，依赖和生成方法同 07。`cargo run -q --locked --offline -- --plan "$D/Intersection.syntax.json"` 看根 setter 路由、派生顺序和 writer 分组，换成 Retained 查看有序路径。`cargo test --offline update_plan` 跑分组测试；`node "$D/observe.mjs"` 用 Node 模拟宿主、在内存中给真实队列计数；`nsh test "$D/Native.test.tsx" --release --trace` 单独验证原生变更。

`src/update.rs` 只在纯数值静态根按替换后的完整物理读取集合分组。直接路径按组排队，单 writer 不生成包装；有序路径在 `update0` 计算完派生值后按组判断。挂载仍按原顺序。不要用 `sources` 替换直接读取，不合并动态区域，也不从宿主变更数推断 JS 回调数。

## 实验 09：统一官方 AST 路径（新模板首选）

```sh
D=experiments/09-control-flow
node official.mjs --syntax "$D/Mixed.marko"   # v4 JSON，组件边界仍在；依赖沿用实验 04
node official.mjs --ast "$D/Mixed.marko"      # Rust 展开后的模板；也可用 --ir / --plan / --js
node official.mjs --semantic experiments/07-semantic-ir/Chain.marko
node "$D/build.mjs" --check                  # 去掉 --check 重建 09；先确保教学后端基线是最新的
node --test "$D/frontend.test.mjs" && cargo test --locked --offline v4
nsh test App.test.tsx --filter 'Official: for reuses' --release --trace
nsh test "$D/Native.test.tsx" --release
```

`official.mjs` 对所有入口用 `collect(entry, 4)`，通过 stdin 将 JSON 交给 Rust（`-`）；`--js` 输出到 stdout，默认导入 `./nsh-marko-rt.js`，可在模板路径后指定相对生成文件的运行时路径。直接用 Cargo 读 `.marko` 仍是手写教学路径。`--semantic` 仍限静态数值模板，动态模板看 `--ir`、`--plan`。v4 支持 `<if=show>` 和旧 `<if(show)>`、`<for|item, i| of=items>`、布尔/字符串/数组、动态按钮标题、静态按钮 `class`（缺省仍为统一的 primary 样式）和两类固定组件。循环源在外层解析，参数只在体内可读。拒绝动态区域内的组件调用、keyed 列表和任意 JS；不要把按位置复用当成组件身份。`App.test.tsx` 共用三条路径的交互断言。

## 实验 10：动态组件生命周期

`D=experiments/10-dynamic-components`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 Lifecycle 和 Rows；`node official.mjs --ir "$D/Lifecycle.marko"` 并排看两种 lowering——分支内实例是 `local set1_3`，根部固定实例是根槽 `local0_selected`。`nsh test "$D/Native.test.tsx" --release` 验证分支关闭销毁状态、重开重置、固定实例不受影响；Rows 验证每行独立状态与位置语义（同名按钮用 `>> nth=0` 选择）。

动态实例要求 v4、静态 title、只含 `let`；转发 `<call>` 仍拒绝动态位置。状态随行 create/drop，事件直接写行作用域；`const` 在动态实例里报 fixed lifetime。`--plan` 只描述根调度，行内 setter 是编译期反查。不要把位置复用的状态语义当成 keyed diff。

## 实验 11：购物车

`D=experiments/11-shopping-cart`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 Cart；`node --test "$D/frontend.test.mjs"` 验证对象、成员、索引、sum 与 `local` 的规范化；`nsh test "$D/Native.test.tsx" --release` 覆盖数量编辑、增删与空态。`node official.mjs --plan "$D/Cart.marko"` 看派生总额的调度。

v4 新增：对象字面量与对象展开、`a.b` / `a[i]`、表达式边界的 `.slice`、`sum(数组, x => 表达式)`（lambda 参数用 `local` 标记遮蔽外层名字）、动态调用点的 `item=` 输入 props（每行派生槽，create 求值、update 刷新）。`input` 在成员位置是保留字。没有原地变更追踪：改一行就是重建数组再整行替换 props。静态调用点仍只接受静态 title。

## 实验 12：三组对照

`D=experiments/12-comparison`。`SignalCart.tsx`（官方 TSX + signal/computed/If/Each）只在本对照目录使用，是用户明确批准的基准例外：实验室自身运行时与生成物仍禁用 `signal` 等。`CartHand.js` 是手写静态上限组。`nsh test "$D/workload.test.tsx" --release` 先断言三组（含 `../11-shopping-cart/Cart.js`）8 步交互逐步文本一致，再输出每步 ops/commits/mountItems/layouts/textMeasures；数字与结论边界见 `analysis.md`。workCounts 不是耗时，不能据此宣称更快。

## 实验 13：区域内细粒度更新与降低编译税

`D=experiments/13-region-slicing`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 `Slice`；`node "$D/observe.mjs"` 在 Node 内存中对 `RustControlFlow.js`、`Mixed.js`、`Rows.js` 与 `Slice.js` 统计 JS 侧 `writeText` 与行 `update` 调用次数；`nsh test "$D/Native.test.tsx" --release` 验证 `Tax+1`、`Select 1`、`Add`、`Edit 0`（保留行内局部 `likes`）与 `Toggle`（重开重置）。

`reconcile` 第 7 参改为整数位掩码 `dirty = 0`（bit 0 为行 `item`，bit `1..=30` 为子块 `captures`），只读 `index` 或局部 `let` 的项从父级 `update` 剔除，空 `update` 传 `null`；无动态读取的文本改为 `Op::StaticText` 直接 `text(...)`，不逃逸宿主改为局部 `const v{t}`。超过 30 个捕获时安全回退为粗粒度刷新。

## 实验 14：完备动态组件能力（v5）

`D=experiments/14-components`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 v5 `Cart`；`node --test "$D/frontend.test.mjs"` 验证 `<else-if>`/`<else>`、多 props、零闭包回调与拒绝规则；`node "$D/observe.mjs"` 观测 `立减 +10`、`+`、删行与空车切换的 JS 工作量；`nsh test "$D/Native.test.tsx" --release` 跑端到端交互。

v5 在保持 v1–v4 逐字节兼容的前提下新增：`<else-if>`/`<else>`（单 `region` 锚点 + `choose` 切换）、组件多 props（字面量折叠、动态属性按位掩码独立刷新）、零参数事件回调（`onX() {}`、`input.onX()`、`onPress=input.onX` 编译期按调用环境内联）、动态组件局部 `const`（输入派生走 `update{id}`，局部 `let` 派生走 `flush{id}`，`flush()` 对已清空 `scope` 做 `!scope.length` 短路）。不支持带参回调或组件 `children` 内容。

## 实验 15：Keyed `<for by=...>` 与组件身份迁移

`D=experiments/15-keyed-list`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 `KeyedCart`；`node --test "$D/frontend.test.mjs"` 验证 `by="id"` / `by=(x => key)` 规范化；`node "$D/observe.mjs"` 统计 JS 侧 `move`/`update`/`writeText` 次数并检验重复 key 报错；`nsh test "$D/Native.test.tsx" "$D/workload.test.tsx" --release` 验证身份迁移及与 `SignalKeyed.tsx` 的行为等价性与 workCounts。

v5 keyed `<for>` 在父块分配 4 槽，使用 `reconcileKeyed`（$O(N \log N)$ LIS 最小移动 + `move{id}`/`first{id}`），行内位掩码为 bit 0 (`item`)、bit 1 (`index`)、bit `2..=30` (`captures`)。未设 `by=` 的 `<for>` 仍保持 3 槽与零 Map 开销。

## 实验 16：200 行规模基准

`D=experiments/16-scale-benchmark`，依赖与 09 相同。`node "$D/build.mjs" --check` 校验 `Scale200`；`node --test "$D/frontend.test.mjs"` 验证 v5 新增的 `range`、`map`、`filter` 与三元 `?:`；`nsh test "$D/workload.test.tsx" --release` 断言 200 行 `Signal200.tsx` 与 `Scale200.js` 10 步文本一致并输出 `workCounts`；`node "$D/bench.mjs"` 跑 5 次 `--release --trace` 输出中位数/极值微秒耗时与 GC。

## 编译与更新路径

- `Counter.marko` → `App.js` → `App.tsx` 的副作用导入；`ControlFlow.marko` → `ControlFlow.js` 由测试单独 `open`，不要同时挂载两个示例。生成物不手改。保留 Counter 的单一文本更新场景，避免结构增删影响基线。
- `template.mjs` 使用 `htmljs-parser` 读标签、Acorn 读表达式和事件语句。这里只实现 Marko 子集：顶层 `<let/name=value>`、单一宿主根、`View`、`Text` 插值、`Button title=...`、`<if(expr)>` 与 `<for|item, index| of=items>`（索引可省略）。事件必须显式赋值或自增/自减；数组用 `items = [...items, value]` 等替换，不做原地变更追踪。
- `compiler.mjs` 在编译期分配数字槽位，按词法绑定收集每个写入点的读取，生成模块级 writer 和直接调用 `queue(scope, writer)` 的 setter。事件同步更新槽位，所以一次回调内的两次 `count++` 累加而不是覆盖。`nsh-marko-rt.js` 只按 scope 和 writer 身份去重，`queueMicrotask` 在下一次冲刷时读取最终值；不是跨事件或按屏幕帧节流。
- 条件是零行或一行的区域。列表按位置复用，不是 keyed diff。父 scope 保存父节点、隐藏的末尾锚点和当前行数组；每行是独立的扁平 `[外层 scope, item, index, ...节点槽位]`。生成的 `create/update/drop` 处理块内节点，捕获的外层绑定变化通过所属区域传播，不注册运行时订阅。

## Trace 判读与引擎边界

`nsh 0.11.0 (02c8f4f)` 的 `element` 接收 `"view"`、`"text"` 等小写名称。`Button` 降为带 `role="button"` 和 `onPress` 的 View 加文本子节点。`Text` 内容不是 `prop(host, "text", value)`；`writeText` 使用连续三个槽位保存宿主、`text(value)` 创建的原始子节点、上次字符串。该版本没有静态 `setText` / `remove` 导出，`discard` 借 `insert` 将旧节点移动到临时离树父节点，再释放引用。

看 `press(+1)` 下的 **mount items** 与事件后的 **perf commit ops** 两个指标，不要混为一谈。计数器原型从 0 到 1 实测：宿主同一 ID 仅一条 `Text`，引擎侧为 6 ops，不能称为单条 `Op::SetText`。位数改变时还可能触发布局。后续 Rust 阶段若要验证真正的单 Op，优先查看 `crates/nsh-js/src/dom.rs` 的 `RT_EXPORTS`、`insert_value`、`materialize` 和 `crates/nsh-bundler/src/jsx.rs`。先用 `nsh --version` 对齐版本，例如 `git -C ~/Enter/nsh show 02c8f4f:crates/nsh-js/src/dom.rs`；本地 checkout 可能比 CLI 新。Marko 对照实现位于 `~/Enter/marko/packages/runtime-tags/src/dom/` 的 `queue.ts`、`scope.ts`、`control-flow.ts`，不是本项目运行时依赖。
