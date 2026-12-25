# 实验 03：五次 props 传递之后，谁还在执行？

**本例中，Marko 合并了静态模板，Rolldown 删除了未使用的完整输入接口，但没有把更新路径压成从根到叶的一次直写。** 调试版与优化版原始模块、运行时外置和内置的四份 bundle 中，点击都经过四个透传函数和一个叶子写入函数。请区分 JS 语义调用次数和 JIT 优化后的机器调用数。

## 实验设置

`template.marko` 是状态所有者，`count` 从 0 开始，点击按钮执行 `count++`。五条传参边是 `App → level-one → level-two → level-three → level-four → leaf-value`。四个中间文件都只做 `<下一级 value=input.value/>`，没有包装元素、条件、派生计算或本地状态。只有叶子写 `<output>${input.value}</output>`。

使用 npm 官方包 `@marko/compiler` 5.46.0 和 `@marko/runtime-tags` 6.6.0 的 Tags translator，`output: 'dom'`、`modules: 'esm'`，分别设置 `optimize: false/true`。这是纯客户端挂载，不经过 SSR、resume、Rust 或 NSH。使用发行包是因为本地源码工作区缺少编译器的 `dist/types.mjs`，并且 Babel 依赖与声明不符。

从实验项目根目录、Node 24.21.0：

```sh
npm ci --prefix experiments/03-props-forwarding --ignore-scripts --no-audit --no-fund
node experiments/03-props-forwarding/compile.mjs  # 仅生成两组原始 ESM
node experiments/03-props-forwarding/run.mjs      # 生成并运行 jsdom 点击断言
```

## 先读三行编译产物

1. `compiled/debug/template.marko.mjs:8`：根 `$count` 的回调调用 `_levelOne_input_value($scope["#childScope/1"], $scope.count)`，不是直接调用 `_text`。
2. `compiled/debug/tags/level-one.marko.mjs:7-9`：import 将下一层的 `$input_value` 重命名成 `_levelTwo_input_value`。第 8 行把子 scope 和标量传下去。第 9 行另有完整的 `$input(scope, input)` 函数，但它不是这次传值的入口。其余三层同理。
3. `compiled/debug/tags/leaf-value.marko.mjs:5`：`$input_value` 终于调用 `_text($scope["#text/0"], input_value)`。沿 import/exports 查引用即可还原整条路径，不必运行代码猜测。

`compiled/optimized/` 中同一位置仍有链式调用，只是访问键变成了短属性，例如根的 `$scope.b` 和中间层的 `$scope.a`。`optimize: true` 并不等于已交给打包器做跨模块内联。

## 运行观察和证据边界

`run.mjs` 在内存中解析 `.marko` 导入到对应 `.marko.mjs`，不改保存的编译产物。每种模式先运行未插桩版本，再用独立的模块 URL 给 `$input_value`、`$input` 函数入口加计数。挂载完成后清空调用记录，点击一次，用 MutationObserver 观察 DOM，并按引用比较每一层的 scope 与挂载时是否相同。计数是 JS 语义层面的调用，不是性能基准。

调试与优化两种模式，点击调用顺序、scope 数量和 walks 均相同（插桩实测）：

```text
level-one.$input_value → level-two.$input_value → level-three.$input_value
→ level-four.$input_value → leaf-value.$input_value
5 distinct reused child scopes, 0 full $input calls
walks=" b/////D l&&&&&"
<button>+1</button><output>1</output>
```

调试版和优化版各自的原始与插桩运行（共四组）均只有 1 条 `characterData` 变更，原文本节点从 `0` 变成 `1`。遍历指令中五对 `/` 和 `&` 分别进入和退出子作用域；参见 `@marko/runtime-tags` 调试运行时 `walkInternal` 对字符码 47、38 的处理。模板只产生 button 和 output 两个元素，但有五个不同的子 scope；它们不是五个额外的 DOM 元素。

首次运行把调试和优化运行时放在同一个 document，优化版单击得到 `2` 而非 `1`。两个运行时都注册 document 级委托监听，疑似互相干扰。每种模式单独创建 document 后四组测试全部通过；未单独证明重复触发的具体机制，不将它归因于编译优化。

## 打包对照：删除未用代码不等于内联

```sh
node experiments/03-props-forwarding/bundle.mjs        # Rolldown 1.2.11，基于未插桩的 optimized ESM
node experiments/03-props-forwarding/run.mjs --bundles # 只加载已有的四份产物
```

| bundles/ 文件 | 原始字节 | 点击时转发函数 | 叶子函数 | DOM 变化 |
|---|---:|---:|---:|---:|
| external.mjs | 1935 | 4 | 1 | 1 |
| external.min.mjs | 648 | 4 | 1 | 1 |
| included.mjs | 12134 | 4 | 1 | 1 |
| included.min.mjs | 4216 | 4 | 1 | 1 |

外置版不含运行时体积。四次均从 `0` 更新为 `1`，原文本节点保持不变。`run.mjs --bundles` 不修改 bundle；用 Node Inspector 的 `Profiler.startPreciseCoverage` 开启函数计数，挂载后取一次覆盖率清零，点击并等调度结束，再按源码区间匹配五个 `(scope, value) => next(scope.a, value)` 形状的函数，每个计数必须为 1。这个断言针对锁定版本，若换编译器导致输出形状变化，需要重新检查。计数器按源码顺序打印，不代表调用顺序；调用方向从函数体确定。精确覆盖率影响 V8 优化，不用它判断 JIT 内联或耗时。

沿 `bundles/external.mjs:35` 向上追到 29、23、17、11、5 行：完整 `$input` 及未使用的子模板默认导出已被删掉，`$input_value` 仍相互调用。外置压缩版为 `p → d → l → s → a → i`（`i` 是 `_text`），内置压缩版为 `oe → Y → q → G → U → z`（`z` 写文本）。压缩改了名字，没有消除转发。

手动把五个函数的形参替换成实参，可把更新回调理解为 `scope => _text(scope.b.a.a.a.a.a, scope.c)`（只说明地址路径，非实际产物；实际先读取 `scope.b` 和 `scope.c` 再逐层取 `.a`）。`b` 取 L1，四次 `.a` 到 Leaf，最后一次 `.a` 取文本节点。**即使完成函数内联，仍然不等于消除了子 scope**。若要缓存节点直达地址，还需证明叶子在整个使用期内不被替换，或在分支重建时刷新缓存。

## 对编译器设计的启示

组件边界仍能作为模块接口和实例地址存在，渲染更新却可以细到单个输入字段。这个例子中，需要区分三种优化：**模板合并**（没有中间 DOM 包装）、**按字段传播**（不重算整个输入对象）、**跨模块消除转发**（是否还存在逐层调用）。前两种不能证明第三种。即使打包器内联所有函数，也要再检查是否仍沿五个 scope 取地址。
