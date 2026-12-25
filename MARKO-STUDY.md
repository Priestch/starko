# Marko 6 源码学习笔记

目标：先读懂官方编译产物，再决定 Rust 实验要复现什么。用写 Babel 插件时熟悉的 visitor、`path.scope.getBinding()` 和 `referencePaths` 作起点。把编译时的词法作用域、运行时保存数据的 scope 和原生视图树分开讨论。

**证据范围**：本机 `~/Enter/marko`，提交 `6e79a64814d`，`@marko/runtime-tags` 6.6.0，`@marko/compiler` 5.46.0。下文路径相对 `packages/runtime-tags/src/`。例子来自仓库中的 `dom.bundle.debug.js` 测试快照，并非本次重新编译的生产包。结论限定于 Tags API 的这些例子，不推广到旧 Class API 或所有动态标签。

独立实测：[实验 03：五层 Props 透传](experiments/03-props-forwarding/analysis.md)。与下方官方快照不同，这个实验保留了实际编译出的 ESM 和点击测试。调试与优化版均实测逐层传递单个字段，不必逐层重渲染。对 `optimize: true` 的输出再做 Rolldown 1.2.11 打包（运行时外置或内置、压缩或不压缩），四份 bundle 都保留四个转发函数与一个叶子写入函数。V8 函数计数显示，点击时五个函数各执行一次，DOM 只变更一次。这是 JS 层观察，不是机器码或性能结论。

## 01　组件还在，为什么更新不必经过组件 render？

从 `__tests__/fixtures/basic-component-input/` 开始，依次看 `template.marko`、`tags/my-button.marko`、`__snapshots__/dom.bundle.debug.js`。父模板把 `clickCount` 作为 `text` 输入传给 `my-button`，子模板把 `text` 显示在 button 内。快照第 7、15、17 行（略去纯函数标记）：

```js
const $text = ($scope, text) => _text($scope["#text/1"], text);
const $template = $template$1;
const $clickCount = _let("clickCount/1", ($scope) =>
  $text($scope["#childScope/0"], $scope.clickCount));
```

这里有三种不同的关系：

| 问题 | 实际证据 | 不能据此推出 |
|---|---|---|
| 初次创建什么？ | 父模板复用子模板的静态 `<button> </button>`，没有额外的组件宿主元素 | 所有组件都在编译时被彻底内联了 |
| 数据和节点属于哪一个实例？ | 父 scope 保存 `#childScope/0`，子 scope 保存 `#text/1` | 所有节点都塞进一个全局扁平数组 |
| `clickCount` 变化时执行什么？ | 父状态的更新函数直接调用子级 `$text`，本次不必重新计算完整 `$input`、重绑事件或比较子树 | Marko 完全没有运行时或订阅 |

绑定回答“这个名字指哪个声明”；依赖分析回答“这个声明变了影响哪些表达式”；scope 提供“这次更新的是哪个实例”。同一个 `$text` 函数拿到不同子 scope 就能写不同按钮。**组件的组织边界、生命周期边界和更新粒度可以不同。**

反例检查：`basic-nested-scope-custom-tag/__snapshots__/dom.bundle.debug.js:14-26` 有 `_closure_get`、`_closure` 和动态内容。`common/types.ts:13-42` 定义 `ParentBranch`、`BranchScopes`、`Owner`、`ClosestBranch`、`Subscriptions` 等关系。`dom/scope.ts:64-110` 遍历相关分支并清理订阅、移除节点。这些关系服务于所有权、生命周期和更新，不等同于一棵逐组件重渲染、逐层 diff 的虚拟树。

## 02　从 Babel 引用到更新函数

1. 看 `__tests__/fixtures/basic-counter/` 的原文和 DOM 调试快照。找出静态 `$template`、定位节点的 `$walks`、挂载入口 `$setup` 和更新函数 `$clickCount`。先区分 `${clickCount}` 的渲染读取和 `clickCount++` 的事件读写。
2. `translator/core/let.ts:79` 在分析阶段调用 `trackVarReferences`、`mergeReferences` 和 `setDerivedFrom`。跟进 `translator/util/{references,bindings,slots,signals}.ts`。重点不是把所有同名 Identifier 都改掉，而是解析到同一声明并判断引用上下文。
3. `dom/signals.ts:41` 的 `_let` 接受编译器提供的回调。初始化与后续写入走不同路径；后者在值变化且有工作时调用 `schedule()` 和 `queueRender`。`dom/schedule.ts:7`、`dom/queue.ts:26` 处理时序和合并。真实调度还含后续帧任务，不等同于实验的单个微任务。
4. 对照 Rust：`cargo run -q -- --ast Counter.marko`、`cargo run -q -- --ir Counter.marko`、`cargo run -q -- --js Counter.marko`。试改 `src/tests.rs` 的 `reads_are_inverted_and_deduplicated_per_writer`，预测哪个 writer 会多出一条依赖，再跑 `cargo test reads_are_inverted`。

**重要区别**：Marko 有 signal 函数和运行时调度；`dom/scope.ts:13` 的 `createScope` 创建对象，不是 JS Array。实验中的数字数组、`queue(scope, writer)` 和不调用 NSH 动态响应式 API 是我们的实现选择。`src/parser.rs` 是教学子集，不代表 Marko 官方解析器。Rust 教学解析器的两个基线模板只有宿主、内置 Button 和控制流；实验 05 另用官方前端处理受限的跨文件透传。

## 04　换前端，不换原生宿主

[实验 04：官方 AST → Rust → NSH](experiments/04-official-ast-nsh/analysis.md) 对照 `assign-multiple-derived-chain`，区分模板语法、绑定和更新顺序。先预测同一个事件中 `count++` 和 `seen = doubled` 分别读到哪一版值，再看 `Batch.marko` 的断言。实验状态和复现命令见链接。

## 05　能否消除纯透传组件？

[实验 05：五层透传与直写对照](experiments/05-static-forwarding/analysis.md) 复用实验 03 的四个中间模板。v2 JSON 仍保留五层调用，Rust 在绑定前按调用点展开。五层版与直写版生成的 JS、NSH 发布 bundle 和 QuickJS 发布字节码分别逐字节相同。两个调用点共用定义却分别更新 ID 10 和 20。这个结论只适用于已证明是恒等传递的组件，不等于 Marko 官方编译器默认删除了这些边界。

## 06　有局部状态是否就需要子 scope？

[实验 06：两个计数器，一个根数组](experiments/06-static-state/analysis.md) 把 `counter-card` 的同一份声明按两个固定调用点分别重命名。词法环境独立、物理存储合并，发布字节码与手写展开版相同。再读 `destroy-child-state-with-parent-branch`：分支重建时该重置哪份状态？这里的静态方案还不能处理独立生灭的调用点。

## 07　Binding、Reference、Section（源码课，revision 6e79a64814d）

### 只记住五句话

1. **AST** 描述代码的语法结构，不直接给出状态变化后的更新路径。
2. **Binding** 表示变量的声明身份，不是变量的名字，也不是最终的存储地址。
3. **Reference** 表示变量的使用关系，不是每次引用都会形成响应式依赖。
4. **Section** 是编译期分析和生成模板代码的单位，不等同于 JavaScript 词法作用域，也不必与运行时对象一一对应。
5. **跨作用域访问值和跨作用域传递更新是两个独立问题**：能读到外层变量，不等于要在它变化时收到通知。

验证第 5 条：在下面的探针中，外层再加一个 `open` 按钮执行 `count++`，内部事件保持不变，只把 `${count + local}` 改为 `${local}`。官方 DOM 产物仍通过 `$scope._` 访问外层 `count`，但 `_if_closure` 和 `_or` 消失。按 `open → +1 → open`，jsdom 实测两版文本分别为 `11 → 13 → 14` 和 `10 → 11 → 11`；最后一次只改外层状态，第二版没有 DOM 变更。

上一课先确认了运行时侧：普通子 scope 继承 `ClosestBranch`（`dom/walker.ts:65`），`destroyBranch` 置 `Gen = 0`（`dom/scope.ts:64`），待执行的渲染在 `dom/queue.ts:206` 按 `Gen !== 0` 跳过。`<show>` 不销毁内容，其内部 `<let>` 与外部状态共用一个 scope（fixture `show-tag-interactive-body`）；`<if>` 的分支初始化在分支 setup 内（fixture `destroy-child-state-with-parent-branch`）。`translator/core/if.ts:229` 的 `flattenTextOnlyConditional` 在分析前消除纯文本条件分支。

本课读了 translator 三个核心模块，并用官方编译器实测了一个探针模板：

```marko
<let/count=0>
<div>
  <if=(count > 0)>
    <let/local=10>
    <span>${count + local}</span>
    <button onClick() { count++; local++ }>+1</button>
  </if>
</div>
```

实测产物（`output: 'dom'` debug）可逐行对应概念：根 section 只有 `#div/0`、`count/1` 两个槽；`if_content` section（名字来自 `ensureBodySection` 的 `标签名 + "_content"`）有自己的 `#text/0`、`#button/1`、`local/2` 和 setup。`${count + local}` 读两个绑定，生成按读取集合命名的交集信号 `_or(3, ...)`，名字 `count__OR__local` 来自 `bindings.ts:506`。`local` 的 `_let` 直接把交集信号作为回调转发（`Signal.forwards`）。跨 section 读 `count` 生成 `_if_closure`：父的 `$count` 变化时调 `ownerSignal`，它先检查分支 `Gen > 0 && Gen < runId` 再把渲染排进分支 scope（`dom/signals.ts:290`）；分支 setup 调 `._` 注册首次渲染。事件里 `count++` 经 `$scope._` 写回父 scope，`local++` 留在本 scope。

源码要点：Binding 在 `util/bindings.ts:30`（含 dom 节点绑定 `#div/0`）；引用按**表达式**记录在 `binding.reads`，`Read.comparedTo` 记录 `===` 参与（keyed 选择器优化的数据来源），`references.ts:528` 处理 `count++` 与 `+=`（引用了 Babel #11313）；`trackReferencesForBinding` 区分同 section 局部读（保持词法）与跨 section 读（闭包）。Signal 按 `(section, 读取绑定集合)` 记忆化（`util/signals.ts:286`）。`<let>` 的分析链在 `core/let.ts:79`：`ensureSection → trackVarReferences → mergeReferences → setDerivedFrom`；没人读也没人赋值的绑定会被剪掉（`binding.pruned && !binding.assignments`）。对照 Rust 编译器：Section 的部分职责对应 Block；交集信号近似 `update0` 的 changed 条件，闭包读取与更新传播分别类比 `outer()` 和 `captures`。实验 07–08B 已将声明身份与槽位分开，并在静态数值子集上分析来源、剪枝和内联，尚未实现官方按读取集合去重的信号和完整的 reason/sources 系统。

## 08　finalizeReferences：声明、计算、存储和更新不是一回事

### 在上一课五条原则的基础上，再增加五条

6. **声明身份与存储位置是分离的。** 不同 Binding 可以共享存储，也可以最终不需要存储。
7. **一个变量没有被使用，不代表产生它的计算可以删除。** 删除计算之前必须考虑副作用。
8. **别名和派生值不是同一种东西。** 即使计算结果相同，它们的读取时机和可观察语义也可能不同。
9. **直接依赖与最终变化来源是两个不同的问题。** 多个直接依赖可能共享同一个变化来源，因此不一定需要独立调度。
10. **编译器优化的首要原则是保持程序可观察行为不变，而不是尽可能减少代码。**

复现：[探针](experiments/03-props-forwarding/finalize-references.mjs) 复用实验 03 的锁定依赖。Node 24.21.0 下运行以下两条命令。脚本在进程内给 `@marko/runtime-tags` 6.6.0 的 `dist/translator/compile.js` 加两个观察点：`finalizeReferences()` 前保留 Binding 对象，`allocateIds()` 后读取它们的最终字段。**不是两份快照**，`reads(expr)` 是裁剪后的表达式数，`state` 只展示 `sources.state`。随后打印真实 ESM，最后两个案例还执行 jsdom 点击断言。不写入依赖或上游；内部代码的定位点随版本可能改变。

```sh
node experiments/03-props-forwarding/finalize-references.mjs
node experiments/03-props-forwarding/finalize-references.mjs --optimized
```

### 先看事件：为什么 `+ 0` 在这里不能删？

```marko
<let/count=0/>
<const/a=count/>
<let/seen=0/>
<span>${count}:${seen}</span>
<button onClick(){ count++; seen = a }>+1</button>
```

只改 `a` 的右侧。对这个从 0 开始的整数计数器，两个表达式在一次渲染完成后数值相同，但在同一个事件中间不等价：

| `a` 的右侧 | 官方 debug 事件中的读取 | 官方 DOM 初次 → 点击 → 点击（两种模式实测） | 08A 接入前 Rust → NSH 对应探针 `Now:Seen` |
|---|---|---|---|
| `count` | `$seen($scope, $scope.count)` | `0:0 → 1:1 → 2:2` | `0:0 → 1:0 → 2:1` |
| `count + 0` | `$seen($scope, $scope.a)` | `0:0 → 1:0 → 2:1` | `0:0 → 1:0 → 2:1` |

`translator/core/const.ts:44-72` 在分析时已区分两者：绑定到已知 Marko 声明且未提升的 Identifier 可以走别名路径；普通表达式走 `setDerivedFrom`。`util/references.ts:282` 先取 `aliased?.canonical`，`util/bindings.ts:232,439` 让直接别名共享存储归属。不要把属性解构、rest 和提升读取都当整值别名。事件中的延迟读取由 `util/finalize-references.ts:846,884,959` 分类，`util/signals.ts:472` 让后续调用需要的值留下来。`dom/signals.ts:62-69` 的 `_let` 先写再排队；第二版的 `_const` 在 `$count` 的渲染回调里才收到新值，并非 `_const` 自己总要排队。

表中 NSH 对照用实验 04 的 `parse/normalize`、`--js` 和临时 `View`、两个 `Text`、一个 `Button onPress`，`nsh test <entry.js> --trace` 连按两次。旧后端为每条声明分配槽位，在 update 中计算派生值，两版事件均为 `set0(scope, scope[0] + 1)` 后 `set2(scope, scope[1])`。**直接别名有可观察的语义差异**，不是只省一格存储的优化。

[实验 08A](RUST-LAB.md) 在同一个 [Timing](experiments/07-semantic-ir/Timing.marko) 事件里对照两种读取。`src/ir.rs:148-152` 让别名共享原槽，保留 `<const>` 的只读约束。NSH 实测 `count: alias读数, derived读数` 为 `0: 0, 0 → 1: 1, 0 → 2: 2, 1`，两列分别与官方 DOM 一致。实验 04 的 `doubled=count * 2` 仍然是普通派生值。

### 回到分析：哪些决策在什么时候发生？

`translator/visitors/program/index.ts:100-103` 的次序是 `finalizeReferences → solveReasons → finalizeRegistrations → allocateIds`，后面还有 translate。下列路径相对 `translator/util/`：

1. `finalize-references.ts:95-154` 先按仍会发射的表达式收集赋值，再剪枝，再复查赋值。即使只写不读，跨区赋值也需要 owner 路径。`pruneBinding:705` 递归问「谁在使用这次计算的结果」，中途重遇同一个 binding 先保守视为未剪。`references.ts:1076,1179` 双向记录派生关系，删除纯表达式时也撤销其对输入的读取，所以无用的链可以逐级消失。**裁掉声明不等于可以丢弃求值**：`impure` 中 `unused` 被剪，`console.log(count)` 仍在 `$count` 更新函数里。官方 fixture：`unused-pure-values`。
2. `resolveReads:156,911` 对每个表达式区分延迟读取、常量、活跃读取和跨区访问；`getCanonicalIntersection:1017` 在同一 Section 内复用相同的多绑定集合。`content-derives.ts:36` 补内容体的派生关系。`resolveBindings:282,579` 求来源并整理 Section 成员，只有 `canonical === binding` 的绑定自行加入。`known-tag.ts:496` 汇总 `<define>` 形参各调用点的来源，然后运行已登记的 finalizer，加入 Section 和表达式的 reasons。
3. `sources.ts:10` 的 Sources 描述变化来源（state、param、global 和 always 标记）；`slots.ts:31-44` 的 reason 表示哪些变化会让客户端在恢复后需要该位置或判断。`solve-reasons.ts:73` 重复合并，直到版本不再变，再处理调用和 renderer。不要把这些恢复需求等同于 NSH 的 dirty 标志。
4. `allocateIds:382` 先尝试找交集的共同来源，再按 walker 访问次序给 DOM 编号，穿插其余绑定和需要调度的交集。`signals.ts:472,630,663,831` 在生成时还要判断是否存值、是否内联、是否可以只传参数。**编号不保证产生实际的 scope 写入。**

### 只改消费位置，观察三种代码生成

固定 `<let/count=0/><const/a=count * 2/><const/b=a + 1/>` 和 `count++` 按钮：

| 消费位置 | 观察结果 |
|---|---|
| `${count}` | `a`、`b` 都被剪，两个运算消失。 |
| `${b}` | `a`、`b` 没被剪，有 ID 3、4；生成时内联为 `$scope.count * 2 + 1`，无两个独立存储。 |
| `${b + b}` | `b.reads.size` 是 1，但同一表达式内有两次读，`isInlinedValue` 还会检查记录数组。生成 `$b($scope, b)` 用形参两次，不重复求值。 |
| 两个元素各 `${b}` | `b.reads.size` 是 2，同样用一个形参写两个节点。多一个 DOM 节点使 `count.uid=2` 而 `count.id=3`。 |
| `${a + b}` | 直接读 `a`、`b`，最终 `state` 来源都是 `count`。此例生成 `_const` 存两值，然后在 `$count` 回调里直接调用 `$a__OR__b`，没有 `_or(...)`。 |

另两个对照：`a=count; b=a; c=b` 显示 `${c}` 时 `a,b` 被剪，`c` 是 `count` 的别名；保留 `$c` 函数不代表保留 `$scope.c` 存储（debug 命名，优化模式的字母是编码后的访问器）。独立可写的 `count`、`other` 则为 `${count + other}` 分配交集 ID 5 并生成 `_or(5, ...)`。`finalize-references.ts:544` 还检查同区、别名、上游交集和返回值等限制，`signals.ts:348` 据 `meta.source` 决定能否直接执行。不能仅数表达式里有几个名字，也不能凭 `__OR__` 函数名判断。对照官方快照 `const-alias-chain` 和 `intersection-single-state-source`。

Rust 对照见 [实验 08B](RUST-LAB.md)。`Pruned.marko` 先去掉无消费者的纯计算，再把唯一活跃读取内联；`Shared.marko` 的重复读取保留一个槽位而非复制计算。官方 `signals.ts:663-690` 还检查暴露、赋值、属性别名、纯度、函数内读取等条件，不能把我们的静态数值规则推广到任意 Marko 程序。

## 09　Signal：从读取集合到更新函数

### 再记五条（接第 07、08 节）

11. **编译期 Signal 描述要生成的更新工作，不是某个实例的当前值。** `translator/util/signals.ts:123` 中的 `render` 和 `effect` 装的是 Babel 语句节点。
12. **同一 Section 内，规范化后相同的响应式读取集合可以共享一个更新入口。** 共享触发条件不意味着表达式相同或只写一个节点。
13. **声明顺序和执行顺序解决不同问题。** 编译器要使函数引用在模块初始化时可用；运行时要让上游更新先于依赖它的工作。
14. **首次渲染要等所需输入就绪，后续更新不必等所有输入都改变。** 这是本例运行时 `_or` 的两条路径，不适用于已折叠到单一来源的交集。
15. **调度请求、实际入队、回调执行、写入函数调用、宿主变更分别计数。** 不要从最后一个数字反推前面几个。

```marko
<let/a=1/><let/b=10/>
<const/sum=a+b/>
<span>${sum}</span><i>${b - a}</i>
<button onClick(){ b++; a++; a++ }>go</button>
```

对照官方 `__tests__/fixtures/counter-intersection/`：快照 `__snapshots__/dom.bundle.debug.js:4-12` 中两个按钮各显示本地值，又共享一个总和；这里去掉两个单独读取，用同一对输入计算两种结果，并让一个事件写两个状态。

### 从 visitor 到 JS

路径相对 `packages/runtime-tags/src/`。`translator/util/finalize-references.ts:1017` 让同一 Section 内成员相同的交集共用同一个数组对象。`translator/util/signals.ts:278-306` 规范化后直接用对象身份查 Section 的 Map；没有响应式绑定的工作可归入 setup。`core/let.ts:141` 和 `core/const.ts:87` 通过 `initValue` 和 `addValue`（相对 translator）把计算挂到输入的 Signal 上；`visitors/placeholder.ts:152` 通过 `addStatement` 把 `_text` 的调用 AST 加入 `render`。`subscribeToBinding:932` 修改的是编译期记录，不在点击时发现新依赖。

探针在 `writeSignals:1058` 入口读到五个计划：`$setup.values` 有 `$a,$b`，`effect` 有事件安装语句；`$a`、`$b` 都指向同一个 `$a__OR__b`；这个交集有一条直接 render（差）和一条 value（sum）；`$sum` 自己有一条 render（和）。`writeSignals` 递归处理 values 和 intersections，用 `seen` 避免重复生成。`buildSignalFn:751` 把值的处理追加在已有语句后面，`pushSignalCall:632` 在满足 `isInlinedValue:663` 时合入 `$sum` 的 render；`read-replacement.ts:124` 用表达式替换使用处。因此输出中先写差再写和，没有独立 `$sum`。`toScopeFn:859` 还能把只做 `scope => fn(scope)` 的包装简化为 `fn`。

```js
const $a__OR__b = _or(5, $scope => {
  _text($scope["#text/1"], $scope.b - $scope.a);
  _text($scope["#text/0"], $scope.a + $scope.b);
});
const $a = _let("a/3", $a__OR__b);
const $b = _let("b/4", $a__OR__b);
```

### 运行时证据

[独立探针](experiments/03-props-forwarding/signals.mjs) 复用实验 03 依赖，进程内观察官方 6.6.0 的编译器和 DOM 运行时，未改写生成的应用模块或磁盘依赖。Node 24.21.0、jsdom，debug 与 optimized 各跑三组断言。内部定位点、编号和顺序属于此版本的具体观察。

```sh
node experiments/03-props-forwarding/signals.mjs
node experiments/03-props-forwarding/signals.mjs --optimized
```

首次挂载 `a=1,b=10`，两个 `_let` 初始化都调用交集入口；`dom/signals.ts:122` 在 `scope[~5]` 计数，第二次才计算。实测没有 `queueRender` 请求，文本为 `11,9`。后续一次点击：

| 事件 | 请求 | 实际入队 | 取出执行 | `_text` 调用顺序 | 实际字符变更 |
|---|---|---|---|---|---|
| `b++; a++; a++` | 4,3,3,5,5 | 4,3,5 | 3,4,5 | i=8, span=14 | i、span |
| `b++; a++` | 4,3,5,5 | 4,3,5 | 3,4,5 | i=9, span=13 | 仅 span |
| `if (a > 1) b++; a++` 首次点击 | 3,5 | 3,5 | 3,5 | i=8, span=12 | i、span |

`dom/signals.ts:62` 同步写状态再调度。`dom/queue.ts:26,70,235` 对本例非负 key 按 scope 和 runId 去重，用最小堆按 `scopeKey * 1e6 + signalKey` 取出。3、4 执行的是同一个交集入口，但 key 不同；它们各请求一次 5，只有 5 的回调真正执行两条 `_text`。`dom/dom.ts:182` 比较规范化后的字符串，避免相同值写回。第三例保留 `b` 可写的可能，实际点击只改 `a`，证明更新不必等 `b`。

对照 Rust [实验 08C](RUST-LAB.md)：`src/update.rs:27` 在槽位分配后按相同的直接读取集合分组。没有存储派生值时直接排队组入口；需要有序计算时 `src/emit.rs:40` 在 `update0` 内先计算派生值，再对每组判断一次。`nsh-marko-rt.js:5-17,28` 按 scope + 函数身份去重并缓存上次字符串。与官方探针不同，[Intersection](experiments/08-update-plan/Intersection.marko) 的两个 setter 直接排队同一个函数，没有中间输入回调或堆排序，挂载时仍按模板顺序调用各 writer。`b++; a++; a++` 在 Node 队列探针中为 3 次请求、1 次入队、1 次执行，先算和再算差。不能把它等同于官方 `_or` 的实现或用两个运行时的请求数比较性能。

## 10　内联、剪枝与更新计划（接第 09 节）

### 实验 08B：哪些计算要留下？

16. **一个引用是否有效，取决于使用它的计算本身是否仍然需要存在。**
17. **死代码消除是删除无用计算，表达式内联是改变有用计算的执行位置。** 删除前要确认没有必须保留的副作用或异常。
18. **引用集合的大小不等于实际读取次数。** `${a + a}` 只有一个依赖，却有两次读取。
19. **响应式编译器替换表达式时，也必须同步转移其依赖关系。**
20. **优化需要证明计算可以被删除、移动或复制，而不能仅凭表达式看起来简单就进行替换。**

### 实验 08C：哪些工作可以一起执行？

21. **响应式编译器不仅要决定存储什么，还要决定执行什么。**
22. **表达式不同，只要触发条件完全相同，就可能共享一个更新入口。**
23. **变化来源相同，不代表更新条件相同。** 中间派生值可能阻止变化继续传播。
24. **编译期的更新计划不必作为数据结构保留到运行时。** 它可以被直接编译成函数、条件判断和调用关系。
25. **优化不是单一维度的最小化问题。** 减少调度次数可能增加代码体积和函数调用，需要实际测量。

对照 [Rust 实验笔记](RUST-LAB.md) 第 8、9 节：用 `Pruned` 和 `Shared` 检查活跃读取，用 `Retained` 的 Balance 检查派生值如何阻止传播，用 `Intersection` 比较回调数和字节码体积。

## 11　实验 09：从官方 AST 到动态区域

先预测：`<for|items, i| of=items>` 里第二个 `items` 指向谁？把它看成一条声明和一次引用，而非按字符顺序遍历的两个标识符。类比 Babel 的 `path.scope.getBinding('items')`：在 `of` 的路径上应找到外层数组，在循环体的路径上应找到行参数。`referencePaths` 也应按绑定分开。两个位置若都查同一张已被参数覆盖的表，遍历的就不再是外层数组。

对照 `6e79a64814d` 的 `packages/runtime-tags/src/translator/core/for.ts:64,119,137`：官方分别跟踪参数引用、建立 body section、关联参数与迭代输入。`core/if.ts:295` 的条件校验拒绝标签参数形式，推荐值属性。**Source AST 能表示某种写法，不表示当前官方 DOM translator 也接受它。** 本项目在 `experiments/04-official-ast-nsh/frontend.mjs:154` 把 `<if=show>` 的 `value` 和教学模板 `<if(show)>` 的 `arguments[0]` 归一化，后者是兼容语法。控制流交给自己的 Rust 后端，不会运行官方 DOM translator 的条件或列表实现。

26. **不同的语法可以归一为同一个中间节点，但不能丢掉后续语义分析需要的区别。** 例如两种 if 写法能合并，字符串参与时 `x++` 和 `x = x + 1` 却不能合并。
27. **名字在哪个环境中解析，由语言规则决定，不由源码里谁先出现决定。** 循环源查外层，参数只遮蔽循环体内的名字。
28. **一个静态块可以对应多个运行时实例。** 行共用生成函数，每个位置有自己的参数槽与节点句柄。
29. **复用节点不等于复用旧数据。** 按位置复用时，事件应在触发时读取当前行槽，而不是记住初次挂载的 item。
30. **前端支持范围和优化的安全范围可以不同。** 能编译动态区域，不代表可以跨生命周期移动计算、合并写入或展开有状态组件。

对照 [Rust 实验笔记第 10 节](RUST-LAB.md) 和 `experiments/09-control-flow/Mixed.marko`，分别检查语法、绑定、调度和真实交互。

## 12　实验 10：动态生命周期（组件进分支）

先预测：`<if=show><counter-card title="A"/></if>` 里，counter-card 的 `count` 应该存在哪？官方 Marko 的答案是**跟着分支 scope 走**：`dom/renderer.ts:34` 创建带 Owner 的 branch，`dom/control-flow.ts:488,526` 切换分支时销毁旧的，`dom/scope.ts:64-110` 的 destroy 把 Gen 置零、清后代 branch 和订阅，`dom/queue.ts:206` 在执行排队工作前校验是否过期。重开分支是重新渲染，不是恢复快照。

对照 `6e79a64814d` 这些行为后，Rust 原型（`experiments/10-dynamic-components/`）做了同语义的不同实现：

- **同一组件两种 lowering**：固定调用点 alpha 重命名进根槽；动态调用点把声明分配进所在 Block 的行作用域，随 `create` 初始化、随 `drop` 清零。
- **过期调度**：官方用运行时 Generation 校验；原型靠「行内 setter 只能被存活行里的事件排队、微任务在同一任务末尾冲刷」的结构保证。都正确，代价不同——前者容纳任意拓扑，后者把证明放在编译期，代价是动态实例暂不支持 `const`。
- **位置语义**：未 keyed 的 `<for>` 行里，组件状态属于位置不属于数据；Swap 后计数留在原位。官方 keyed diff 会让状态跟着 key 走——这是语义决策，不是实现细节。

31. **同一个组件定义，可以按调用点的生命周期选择不同的存储策略。** 编译器选 lowering，源码不变；两条路径的可观察语义必须一致。
32. **销毁一个实例要同时处理三件事：原生节点、状态槽位、已排队的更新。** drop 覆盖前两件，第三件要么结构上不可能，要么需要运行时校验。
33. **分支重新打开是重新执行 create，不是恢复旧状态。** 要不要保留状态（keyed、keep-alive）是语义决策，不是实现细节。
34. **防过期更新有两条正路：运行时校验（Generation），或让结构上只可能在存活实例上排队。** 一个灵活，一个把证明负担移到编译期。
35. **按位置复用的列表里，组件状态属于位置而不属于数据。** 换 keyed 复用时，这条语义必须跟着变。

对照 [Rust 实验笔记第 11 节](RUST-LAB.md)：`Lifecycle.marko` 看销毁与重置（Fixed 实例不受影响），`Rows.marko` 看位置语义。

## 13　实验 11：购物车（对象与表达式作用域）

购物车把「真实应用」需要的数据形状一次补齐。两个最值得对照官方的点：

**其一，表达式也需要作用域。** `sum(items, item => item.price * item.qty)` 里 `item` 是表达式内部的绑定，遮蔽任何外层同名变量——就像 Babel 里 arrow 参数的 `path.scope`。我们的前端把参数读取规范化成独立的 `local` 节点，让所有替换遍历跳过它（`MARKO-STUDY` 第 08 课的 `finalizeReferences` 处理的是同一类问题，只是粒度在模板语句级）。官方 Marko 的 `$` 派生表达式里，Babel 的作用域分析天然处理了这件事；自己写表达式 IR 时，遮蔽是必须显式建模的语义。

**其二，props 的求值时机。** 官方 translator 里，组件输入在调用点按调用者的 Section 求值、通过闭包传入子 Section。我们的动态实例没有闭包，只有槽位：`input.item` 变成行作用域里一个 `__input` 槽，create 时按调用点环境求值，行更新时刷新，组件私有环境以只读方式读取它。「props 是每行的派生值」这个语义，两种架构殊途同归。

36. **表达式语言也有作用域：lambda 参数在表达式内遮蔽外层名字，替换遍历必须尊重它。**
37. **没有可变追踪的语言里，更新对象就是重建引用。** 不可变更新既是语义选择，也换来「引用相等即可跳过未变行」的免费优化。
38. **动态位置的 props 是每行的派生槽：create 时求值、行更新时刷新。** 它的读取属于调用者环境，不属于组件。
39. **聚合把 N 行数据变成 1 个值，依赖仍然只是它读过的那些槽。** 派生不关心数据的形状，只关心读取。
40. **每支持一种新的数据形状，都要重新回答「怎么读、怎么写、何时失效」三个问题。** 对象、成员、索引、聚合各有各的答案，没有免费的通用机制。

对照 [Rust 实验笔记第 12 节](RUST-LAB.md) 与 `experiments/11-shopping-cart/Cart.marko`。

## 14　实验 12：对照的方法（Signal vs 编译 vs 手写）

同一个购物车、三条管线，先回答「怎么比」再回答「谁好」。NSH 官方 TSX 的惯用写法（`signal`/`computed`/全局 `If`/`Each`）与 Marko 编译版、手写静态版在 8 步交互中逐步断言渲染一致，然后才记录工作量。A 组开发过程本身也是个教训：`Each` 的行访问器要在 JSX 表达式内读取，传快照会让 `key="index"` 的行内容滞留——响应式框架里「读取的位置」就是「订阅的位置」，这与我们第 05 课的跨作用域访问原则同源。

41. **对照的前提是行为等价：同一交互序列、逐步断言同一输出，然后才谈数字。**
42. **工作量计数（ops、mount items）与耗时、内存是不同的证据层级。** 前者确定性可比，后者的结论需要专门的基准与环境。
43. **编译器产物与手写代码的差距是「编译器税」，它买回的是结构、可解释性和编译期保证。** 税必须量化，不能假装为零。
44. **细粒度运行时与编译期计划各自省的东西不同：前者省不必要的重算，后者省运行时机制本身。** 在引擎边界（如无静态 setText）面前，两者的差距可能由第三方决定。
45. **体积排序可以与工作量排序相反。** 机制放进引擎还是放进生成代码，是分布问题，不是优劣问题。

对照 [Rust 实验笔记第 13 节](RUST-LAB.md) 与 `experiments/12-comparison/analysis.md`。

## 接下来的学习顺序

- **解析与绑定**：手动追一次表达式的分词、优先级、AST、visitor、变量遮蔽。用 `cargo test shadowed_loop_parameter` 验证外层同名变量不会被误订阅。
- **跨组件切片**：沿着 `basic-component-input` 的 `clickCount → text → #text/1` 追 translator。做对照：如果同一父模板里放两个按钮，分别传 `a`、`b`，改 `a` 时谁被调用，谁提供实例地址？先预测，再验证实际产物。NSH 双按钮对照见实验 05 的 `Pair.marko`；官方 DOM 的双按钮对照尚未运行。
- **模板与生命周期**：读 `dom/walker.ts`、`dom/template.ts`、`dom/scope.ts`，解释 `$walks` 如何定位子 scope，`if` 如何销毁分支，插槽的声明者与挂载位置有何区别。
- **列表与选择器**：读 `__tests__/fixtures/for-keyed-selector-if-condition/`、`translator/util/for-selector.ts:56`、`dom/signals.ts:188`。有稳定 key 且编译器证明比较模式合适时，已知前次选择的更新可定位旧行和新行；初始化、恢复、非 keyed 或其他依赖要分别看。不要把此优化当作所有 for 的保证。
- **恢复与原生迁移**：区分 HTML 序列化、resume 和纯客户端挂载；再决定 NSH 是否需要相同机制。先按写入点计数，再分别比较引擎 ops 和宿主 mount items。Rust 实验命令和边界见 `RUST-LAB.md`。
