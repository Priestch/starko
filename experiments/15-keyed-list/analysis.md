# 实验 15：Keyed `<for by=...>` 与组件身份迁移

本实验在 syntax v5 中补齐了 keyed 列表（`<for|item, i| of=items by="id">` 与 `by=(item => key)`），使行级组件状态随数据身份迁移，并在保持按位切片的同时支持动态 `index`。

## 机制

1. **四槽区域与动态 `index` 位掩码**：
   - Keyed `<for>` 在父块分配 4 槽（`parent`, `marker`, `rows`, `Map<key, row>`），未设 `by=` 的 `<for>` 仍保持 3 槽与零运行时 Map 开销。
   - Keyed 行块的位掩码布局为：bit 0 = `item`，bit 1 = `index`，bit `2..=30` = 外层捕获（最多 29 个捕获）。当相邻行被删除或前置插入时，`item` 未变的存活行只收到 `dirty = 2`（`index` 位），因此只刷新 `#${pos + 1}`，完全跳过 `name`、`subtotal`、`net` 等仅依赖 `item`/`tax` 的 writer。
2. **倒序锚点最小移动（`reconcileKeyed`）**：
   - 首次挂载走前序快路径；更新时先校验新数组无重复 key（重复即抛错），删除消失的 key，再从尾部向头部维护 `anchor`（初始为隐藏 `marker`）与存活队列尾指针 `tail`。
   - 若当前行的旧相对顺序已紧贴 `anchor`，`tail--` 原地跳过（0 次移动）；否则调用生成的 `move{id}(row, parent, anchor)` 借 NSH 的 `insert(parent, node, before)` 原子搬移节点。
   - `move{id}` 与 `first{id}` 仅为 keyed 块及其直接顶层子区域按需生成，普通 unkeyed 模板不产生任何多余代码。

## JS 侧移动与更新观测（`node experiments/15-keyed-list/observe.mjs`）

| 交互 | `move` 次数 | `update` 次数 | `writeText` 调用 |
|---|---:|---:|---|
| `+`（第 1 行 `显示器`） | 0 | 1 | `改 1`, `显示器`, `¥3907`, `共 3 项`, `合计 ¥4375` |
| `✕`（删第 0 行） | **0** | 2 | `#2`, `#1`, `共 2 项`, `合计 ¥3966`（`显示器` 保留 `改 1`） |
| `Prepend`（前置插入） | **0** | 2 | 新行 + `#3`, `#2`, `共 3 项`, `合计 ¥4175` |
| `Swap`（交换前两行） | **1** | 2 | `#2`, `#1`, `共 3 项` |
| `Reverse`（3 行反转） | **2** | 2 | `#3`, `#1`, `共 3 项` |
| `Tax+1` | **0** | 3 | `¥3908`, `¥210`, `¥60`, `合计 ¥4178`（跳过全部 `#pos`、商品名、`改`） |

## NSH Signal 对照（`nsh test experiments/15-keyed-list/workload.test.tsx --release`）

| 步骤 | `SignalKeyed.tsx`（`key={r => r.id}`） | `KeyedCart.js`（Starko v5） |
|---|---:|---:|
| 挂载 | 204/1/201/146/32 | 214/1/205/147/32 |
| `+` 第 1 行 | 3/1/3/0/5 | 18/1/3/0/5 |
| `✕` 第 0 行 | 24/1/34/3/4 | 43/1/34/3/4 |
| `Prepend` | 52/1/66/38/5 | 70/1/66/38/5 |
| `Swap` | 4/1/5/1/0 | 13/1/5/1/0 |
| `Reverse` | 5/1/6/1/0 | 14/1/6/1/0 |
| `Tax+1` | 4/1/4/0/8 | 24/1/4/0/8 |

- **宿主页行为与变更项完全对齐**：`remove row0`、`prepend`、`swap`、`reverse` 的 `commits`、`mountItems`、`layouts`、`textMeasures` 两组完全一致（`swap` 同为 5 mountItems / 1 layout、`reverse` 同为 6 mountItems / 1 layout），说明 `reconcileKeyed` 的移动策略与 NSH 原生 `Each` 等价。
- **ops 与体积**：差值仍来自 `nsh:rt` 0.11 无静态 `setText` 原语（每次文本替换多 5 ops）；Release 体积为 `SignalKeyed.tsx` **2916 B JS / 3828 B nshc** vs `KeyedCart.js` **5679 B JS / 6778 B nshc**。
