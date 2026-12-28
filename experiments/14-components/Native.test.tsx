import { expect, open, test } from "nsh/test";

const head = [
  "实验 14 · 完备动态组件",
  "多 props、回调事件、局部 const 与 else 分支",
];

test("14: componentized cart handles multi-props, callbacks, local const and else-if/else", async () => {
  const app = await open("./Cart.js");
  expect(app.texts()).toEqual([
    ...head,
    "机械键盘", "¥399 × 1", "¥399", "+", "−", "✕",
    "显示器", "¥1299 × 2", "¥2598", "+", "−", "✕",
    "共 2 件", "满额免邮 · 合计 ¥2997", "加一件鼠标垫", "立减 +10",
  ]);

  // Local edits++ and parent callback onInc() run together on row 0.
  await app.press("+ >> nth=0");
  expect(app.texts()).toEqual([
    ...head,
    "机械键盘", "¥399 × 2", "已改 1 次", "¥798", "+", "−", "✕",
    "显示器", "¥1299 × 2", "¥2598", "+", "−", "✕",
    "共 2 件", "满额免邮 · 合计 ¥3396", "加一件鼠标垫", "立减 +10",
  ]);

  // Discount prop updates every row's net and the derived total.
  await app.press("立减 +10");
  expect(app.texts()).toEqual([
    ...head,
    "机械键盘", "¥399 × 2", "已改 1 次", "¥788", "+", "−", "✕",
    "显示器", "¥1299 × 2", "¥2588", "+", "−", "✕",
    "共 2 件", "满额免邮 · 合计 ¥3376", "加一件鼠标垫", "立减 +10",
  ]);

  // Removing row 1 drops total below 2000 -> switches else-if to else ("标准运费").
  await app.press("✕ >> nth=1");
  expect(app.texts()).toEqual([
    ...head,
    "机械键盘", "¥399 × 2", "已改 1 次", "¥788", "+", "−", "✕",
    "共 1 件", "标准运费 · 合计 ¥788", "加一件鼠标垫", "立减 +10",
  ]);

  // Removing last row switches <else> -> <if> empty cart and <if> "空车".
  await app.press("✕ >> nth=0");
  expect(app.texts()).toEqual([
    ...head,
    "购物车空空如也",
    "共 0 件", "空车", "加一件鼠标垫", "立减 +10",
  ]);

  // Re-adding mounts a fresh row (edits=0) with latest discount=10.
  await app.press("加一件鼠标垫");
  expect(app.texts()).toEqual([
    ...head,
    "鼠标垫", "¥49 × 1", "¥39", "+", "−", "✕",
    "共 1 件", "标准运费 · 合计 ¥39", "加一件鼠标垫", "立减 +10",
  ]);
});
