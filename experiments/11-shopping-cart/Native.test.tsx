import { expect, open, test } from "nsh/test";

const head = ["实验 11 · 购物车", "对象、派生总额与每行组件"];
const foot = ["共 2 件", "合计 ¥2997", "加一件鼠标垫"];

test("11: cart renders objects, per-row components and the derived total", async () => {
  const app = await open("./Cart.js");
  expect(app.texts()).toEqual([
    ...head,
    "机械键盘", "¥399 × 1", "¥399", "+", "−", "✕",
    "显示器", "¥1299 × 2", "¥2598", "+", "−", "✕",
    ...foot,
  ]);
});

test("11: quantity edits rebuild one row and re-derive the total", async () => {
  const app = await open("./Cart.js");
  await app.press("+ >> nth=0");
  expect(app.texts().slice(2, 8)).toEqual(["机械键盘", "¥399 × 2", "¥798", "+", "−", "✕"]);
  expect(app.texts().slice(-3)).toEqual(["共 2 件", "合计 ¥3396", "加一件鼠标垫"]);
  await app.press("− >> nth=0");
  expect(app.texts()[3]).toBe("¥399 × 1");
  expect(app.texts().at(-2)).toBe("合计 ¥2997");
});

test("11: remove, add and the empty state", async () => {
  const app = await open("./Cart.js");
  await app.press("✕ >> nth=0");
  expect(app.texts()).toEqual([
    ...head,
    "显示器", "¥1299 × 2", "¥2598", "+", "−", "✕",
    "共 1 件", "合计 ¥2598", "加一件鼠标垫",
  ]);
  await app.press("加一件鼠标垫");
  expect(app.texts()).toEqual([
    ...head,
    "显示器", "¥1299 × 2", "¥2598", "+", "−", "✕",
    "鼠标垫", "¥49 × 1", "¥49", "+", "−", "✕",
    "共 2 件", "合计 ¥2647", "加一件鼠标垫",
  ]);
  await app.press("✕ >> nth=0");
  await app.press("✕ >> nth=0");
  expect(app.texts()).toEqual([...head, "购物车空空如也", "共 0 件", "合计 ¥0", "加一件鼠标垫"]);
  await app.press("加一件鼠标垫");
  expect(app.texts()).toEqual([
    ...head,
    "鼠标垫", "¥49 × 1", "¥49", "+", "−", "✕",
    "共 1 件", "合计 ¥49", "加一件鼠标垫",
  ]);
});
