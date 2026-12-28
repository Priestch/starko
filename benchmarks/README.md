# NSH 静态后端工作量基准

在项目根目录运行，使用现有生成物。`App.tsx` 只导入 JS 编译器生成的 `App.js`，**不是** NSH 默认响应式实现。

```sh
nsh --version
nsh test benchmarks/workload.test.tsx --release
node benchmarks/release-sizes.mjs
```

`workload.test.tsx` 分别记录挂载、预热和固定交互。挂载值是 `open` 后首次 `workCounts()` 的读数；交互值是阶段前后累计计数之差，括号内 `/u` 为均值。每次都 `await app.press(...)`，不是在同一个回调里循环点击。发布体积脚本使用临时输出目录，对实验 06 的双实例和实验 08B 的三种算式分别做 release JS、QuickJS 字节比较。改模板后须先按项目说明重新生成。

## 实测：nsh 0.11.0 (02c8f4f)，release

以下计数是**阶段合计**。JS 和 Rust 的单计数器逐项一致；双实例组件 App 与手写展开 Direct 也逐项一致。

| 入口与阶段 | ops | commits | mountItems | layouts | textMeasures |
|---|---:|---:|---:|---:|---:|
| 单计数器，挂载 | 19 | 1 | 19 | 15 | 6 |
| 单计数器，预热 3 次后从 3 到 9（6 次） | 36 | 6 | 6 | 0 | 12 |
| 单计数器，9 到 10（1 次） | 6 | 1 | 2 | 4 | 2 |
| 双实例，挂载 | 35 | 1 | 39 | 20 | 4 |
| 双实例，A、B 各预热一次后，单独点 A 或 B（每组 6 次） | 36 | 6 | 6 | 0 | 6 |
| Batch，挂载 | 31 | 1 | 33 | 16 | 4 |
| Batch，首次点击，Seen 仍为 0 | 6 | 1 | 1 | 0 | 1 |
| Batch，第 2 至第 6 次点击（5 次） | 60 | 5 | 10 | 0 | 10 |

| 入口 | bundle.js (B) | bundle.nshc (B) |
|---|---:|---:|
| JS 单计数器 | 1130 | 1489 |
| Rust 单计数器（实验 13 后；原 1153 / 1535） | 1091 | 1478 |
| 实验 06 App / Direct 各自（实验 13 后；原 1487 / 1919） | 1355 | 1794 |
| 实验 04 App（Doubled）（实验 13 后；原 1151 / 1591） | 1090 | 1521 |
| 实验 04 Batch（实验 13 后；原 1783 / 2281） | 1663 | 2151 |
| 实验 08B Chain / Pruned / Direct（Arithmetic）各自（实验 13 后；原 1052 / 1420） | 993 | 1365 |
| 实验 08C Intersection（实验 13 后；原 2007 / 2455） | 1792 | 2214 |
| 实验 08C Retained（实验 13 后；原 1866 / 2403） | 1743 | 2271 |
| 实验 11 Cart（编译；实验 13 后；原 4721 / 5362） | 4391 | 5164 |
| 实验 12 SignalCart（官方 TSX + signal） | 2575 | 3412 |
| 实验 12 CartHand（手写静态） | 3497 | 4320 |

> 上表为 `nsh 0.11.1 (9b9260c)` 下实验 13 消减编译税后的实测体积；括号内为此前 `0.11.0 (02c8f4f)` 历史基线。实验 13 详情见 [13 的 analysis](../experiments/13-region-slicing/analysis.md)。

08C 分组前 App 为 1134 / 1552 B，Intersection 为 1997 / 2425 B，Retained 为 1867 / 2410 B。前两者增加一个模块级函数，后者在已有 `update0` 中合并条件。调度计数见 [08C 对照](../RUST-LAB.md)，不能把减少队列操作等同于减小产物或降低耗时。

实验 12 的同一购物车三组：体积排序（Signal < 手写 < 编译）与 ops 排序相反——响应式机制在引擎里不占 bundle，编译结构在生成代码里。工作量对照与结论边界见 [12 的 analysis](../experiments/12-comparison/analysis.md)。

08B 前在同一版本上测得 App 1266 / 1709 B、Batch 1850 / 2358 B、Chain 1244 / 1648 B。Batch 保留事件需要的 `doubled`，只内联 `total`；重新运行上面的 Batch 工作量测试，表内各项计数未变。

`ops` 是引擎操作，`mountItems` 是提交给宿主的变更项，可能含布局。相同 ops 不保证相同布局工作。工作量和文件大小都不是耗时或常驻内存；这里没有原生响应式对照组，不能据此声称静态方案更快。测试断言交互结果和固定阶段的 commits、mountItems，其余计数供同版本对照。