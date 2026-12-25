# 实验 12：三种管线，同一个购物车

同一份购物车语义，三条实现路线：

| 组 | 入口 | 路线 |
|---|---|---|
| A Signal | `SignalCart.tsx` | NSH 官方 TSX：`signal` + `computed` + 全局 `If`/`Each`（`key="index"` 对齐位置语义） |
| B Compiled | `../11-shopping-cart/Cart.js` | Marko → 官方 AST → Rust 静态编译 |
| C Hand | `CartHand.js` | 手写静态更新，直接调 `nsh:rt` 原语与共享运行时 |

**公平性约束**：8 步交互序列（挂载、+×6、−、删行、加行、清空、重加），每一步都断言三组渲染的文本列表完全一致（`workload.test.tsx` 第一个用例）。行为不同步的数字没有意义——A 组开发中就因此抓到一个真 bug：`Each` 的行访问器必须 JSX 表达式内读取，传快照会让 `key="index"` 的行内容滞留旧值。

## 确定性工作量（release，ops/commits/mountItems/layouts/textMeasures）

| 步骤 | A Signal | C Hand | B Compiled |
|---|---|---|---|
| 挂载 | 139/1/137/114/27 | 136/1/139/122/31 | 154/1/151/122/27 |
| +1 数量 | **3**/1/3/0/5 | 18/1/3/0/6 | 18/1/3/0/5 |
| +1 ×5 | **15**/5/20/15/31 | 90/5/19/8/30 | 90/5/20/18/31 |
| −1 数量 | **3**/1/3/0/0 | 18/1/3/0/0 | 18/1/3/0/0 |
| 删行 | **28**/1/22/3/6 | 41/1/24/15/4 | 51/1/23/3/6 |
| 加行 | **55**/1/56/44/6 | 57/1/54/47/8 | 66/1/59/47/6 |
| 清空 ×2 | **54**/2/49/37/13 | 69/2/42/35/9 | 89/2/51/40/13 |
| 重加 | **58**/1/57/51/0 | 62/1/54/54/0 | 71/1/60/54/0 |

## Release 体积

| 组 | bundle.js | bundle.nshc |
|---|---:|---:|
| A Signal | **2587 B** | **3424 B** |
| C Hand | 3479 B | 4190 B |
| B Compiled | 4721 B | 5362 B |

## 读数

**1. 数值细粒度更新，Signal 的 ops 优势来自引擎边界，不是调度。** 每次 +1：A 为 3 ops（3 个变化文本各 1 op 的原生 SetText 路径），B/C 为 18 ops——`nsh:rt` 0.11 没有静态 `setText` 导出，`writeText` 每个变化文本要 6 ops 替换 raw text。commits 三组完全相同（每事件 1 次），批处理行为等价。这个 6 倍差距是实验 01 起就记录在案的引擎边界，要缩小它需要引擎侧配合，编译器侧无法独自解决。

**2. 结构性变化（增删行）三组同量级，Signal 略优。** 删行 28 vs 41/51；清空 54 vs 69/89。Signal 的响应式图在结构变化时重建行子树，成本与静态 reconcile 相当甚至更低。

**3. 编译税可以量化。** B 相对 C 每次结构变化多 9–20 ops（+18%–29%），来自 `update0` 派生通道、独立 writer 函数、`__input` 槽刷新和 `Object.is` 守卫；数量更新上 B 与 C 完全相同（18/18）。挂载差距 <15%。

**4. 体积排序与 ops 排序相反。** Signal 最小（响应式机制在引擎里，不占 bundle），编译版最大（通用结构都在生成代码里）。编译版的体积换来的是：更新路径编译期完全确定、可 `--plan` 解释、无运行时图构建。

## 不能说的

- 不能说静态编译「更快」或「更省」：本基准里 ops 全面落后于 Signal，体积也更大。
- workCounts 是确定性工作量计数，不是耗时、内存或 GC；未测更大规模列表（每行组件更多、上百行）与快速连续交互。
- A 组只代表一种惯用写法（每行 `signal` + `computed` 聚合）；TSX 还有别的写法（整表重建、`List` 虚拟列表），成本不同。
- 结论只对这份购物车与这套交互序列成立。

## 复现

```sh
D=experiments/12-comparison
nsh test "$D/workload.test.tsx" --release     # 行为等价断言 + 工作量表
node benchmarks/release-sizes.mjs             # 体积（SignalCart/HandCart/Cart）
printf 'await app.press("+ >> nth=0")\n' | nsh test "$D/SignalCart.tsx" --trace
```
