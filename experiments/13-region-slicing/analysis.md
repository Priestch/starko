# 实验 13：区域内细粒度更新与降低编译税

本实验接续 [RUST-LAB.md](../../RUST-LAB.md) 提出的遗留问题：当外层状态变化时，捕获它的 `<if>`/`<for>` 区域内部如何避免无差别重跑全部行内 writer，并消减静态文本、空 `update` 与局部宿主变量的编译税。

## 机制

1. **编译期静态位掩码切片**：
   - `reconcile` 第 7 个参数从布尔 `capturesOuter` 改为整数 `dirty = 0`。行内传入 `bits = (dirty << 1) | (changed ? 1 : 0)`：bit 0 表示当前行 `item` 变化，bit `1..=30` 分别对应子块 `captures`（`BTreeSet<Slot>`）的每一个外层捕获槽。
   - **Direct 模式**的父块若需要区分多个捕获（或区域写入的 `reads` 与子块 `captures` 不一致），在父块分配一个 `dirty_slot`，由 setter 用 `scope[ds] |= bit` 累加，区域 writer 读取并清零；**Ordered 模式**直接在 `update0` 把 `changed{i}` 拼成位掩码传入 `write0_n(scope, mask)`。
   - `update{id}(scope, dirty)` 对每条 `input` 刷新与行内 writer 计算读掩码 `m = reads_mask(id, reads)`：只读 `index` 或动态组件局部 `let` 的项掩码为 `0`（从父级 `update` 彻底剔除）；全掩码等于 `possible_bits(id)` 时省略 `if` 守卫；空 `update` 省略函数定义并向 `reconcile` 传 `null`。
   - 若单个块的外层捕获超过 30 个（`MAX_MASK_CAPTURES`），安全回退到粗粒度 `update(scope)` 与 `dirty = 1`，不发生 JS 31 位整数溢出。
2. **编译税消减**：
   - **静态文本内联**：无任何动态读取的 `<Text>` 与静态按钮标题不再生成 `write{id}_{n}` 和 3 个槽位，改为 `Op::StaticText` 直接在挂载时 `insert(host, text(...))`。
   - **局部宿主变量（`NodeRef::Local`）**：不逃逸到 `drop{id}` 的 `View`/`Button`/`Text` 宿主改为局部 `const v{t}`，不再占用 `scope` 数组槽位。
   - **精简导入与字符串拼接**：按块实际引用裁剪 `nsh:rt`（含 `text`）与 `nsh-marko-rt.js` 导入，首段为字符串字面量时省去多余 `"" + ` 前缀。

## JS 侧 writer / update 观测（`node experiments/13-region-slicing/observe.mjs`）

| 模板 | 交互 | 行/区域 `update` 调用 | `writeText` 调用 |
|---|---|---:|---|
| `RustControlFlow.js` | `+2`（`count` 0→2） | 3（`if` + 2 行 `for`） | 仅 `Count: 2`（行号、`Pick` 全部跳过） |
| `RustControlFlow.js` | `Add`（追加第 3 项） | 1（仅 `if`，**0 次**行 `update2`） | `Rows: 3` + 新行 `2: 3`、`Pick 3` |
| `RustControlFlow.js` | `Swap`（`[2, 1]`） | 3 | `Rows: 2`, `0: 2`, `Pick 2`, `1: 1`, `Pick 1` |
| `Mixed.js` | `Pick 1 (0)`（改 `selected`） | 3 | 仅 `Rows: 2, selected: 1`、`Selected 1 of 2`（跳过两行按钮文本） |
| `Rows.js` | `Swap` | 2 | 仅 `2`、`1`（跳过组件局部 `Card: 0`） |
| `Slice.js` | `Tax+1` | 3 | 仅 `含税 ¥410`、`含税 ¥140`（跳过项数、商品名、`赞`） |
| `Slice.js` | `Select 1` | 3 | **0 次** `writeText`（仅 `Selected` 分支迁移） |
| `Slice.js` | `Add` | 1（**0 次**已有行 `update2`） | `共 3 项` + 新行 `线材`、`赞 0`、`含税 ¥60` |
| `Slice.js` | `Edit 0`（仅替换第 0 项） | 2（`if` + 仅第 0 行） | `共 3 项`、`客制化键盘`、`含税 ¥610`（跳过 `赞` 与第 1/2 行） |
| `Slice.js` | `+赞`（第 0 行局部点击） | 0 | 仅 `赞 1` |

## Release 产物体积对照（`nsh 0.11.1 (9b9260c)`）

| 入口 | 优化前 JS / nshc (B) | 优化后 JS / nshc (B) | 变化 |
|---|---:|---:|---|
| `RustCounter.js` | 1141 / 1523 | 1091 / 1478 | -50 / -45 B |
| `06 App / Direct` | 1475 / 1907 | 1355 / 1794 | -120 / -113 B |
| `04 Doubled` | 1139 / 1579 | 1090 / 1521 | -49 / -58 B |
| `04 Batch` | 1771 / 2269 | 1663 / 2151 | -108 / -118 B |
| `08B Chain / Pruned / Direct` | 1040 / 1408 | 993 / 1365 | -47 / -43 B |
| `08C Intersection` | 1995 / 2443 | 1792 / 2214 | -203 / -229 B |
| `08C Retained` | 1854 / 2391 | 1743 / 2271 | -111 / -120 B |
| `11 Cart.js` | 4709 / 5350 | 4391 / 5164 | -318 / -186 B |
| `12 HandCart` | 3467 / 4178 | 3497 / 4320 | +30 / +142 B |
| `12 SignalCart` | 2575 / 3412 | 2575 / 3412 | 不变 |
| `13 Slice.js` | — | 4558（bundle） | — |

## 边界

- `nsh test --release` 中的宿主 `ops`/`commits`/`mountItems` 对照（实验 12）未变化：`writeText` 本身在字符串未变时已做短路，本实验减少的是 **JS 侧无效函数调用、表达式重算与静态节点/空函数体积**，不是宿主侧原语。
- 动态组件实例的 `input.item` 仍按对象引用比较，不追踪对象内部字段的细粒度变化。
- 捕获数超过 30 的单个区域回退为全量刷新，避免位运算溢出。
