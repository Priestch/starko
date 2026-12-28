import { expect, open, test } from "nsh/test";

const head = [
  "实验 15 · Keyed 列表与身份迁移",
  "组件状态随 key 迁移，位置变更仅刷新下标",
  "Swap", "Prepend", "Reverse", "Tax+1",
];

test("15: keyed rows migrate local component state and update positions across remove, prepend, swap and reverse", async () => {
  const app = await open("./KeyedCart.js");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "机械键盘", "改 0", "¥409", "+", "✕",
    "#2", "显示器", "改 0", "¥2608", "+", "✕",
    "#3", "鼠标垫", "改 0", "¥59", "+", "✕",
    "共 3 项", "合计 ¥3076",
  ]);

  // Increment row 1 (显示器): its local edits becomes 1, qty becomes 3.
  await app.press("+ >> nth=1");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "机械键盘", "改 0", "¥409", "+", "✕",
    "#2", "显示器", "改 1", "¥3907", "+", "✕",
    "#3", "鼠标垫", "改 0", "¥59", "+", "✕",
    "共 3 项", "合计 ¥4375",
  ]);

  // Remove row 0 (机械键盘): 显示器 shifts to #1 and KEEPS 改 1.
  await app.press("✕ >> nth=0");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "显示器", "改 1", "¥3907", "+", "✕",
    "#2", "鼠标垫", "改 0", "¥59", "+", "✕",
    "共 2 项", "合计 ¥3966",
  ]);

  // Prepend 扩展坞: 显示器 shifts to #2 keeping 改 1.
  await app.press("Prepend");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "扩展坞", "改 0", "¥209", "+", "✕",
    "#2", "显示器", "改 1", "¥3907", "+", "✕",
    "#3", "鼠标垫", "改 0", "¥59", "+", "✕",
    "共 3 项", "合计 ¥4175",
  ]);

  // Swap first two: 显示器 moves to #1, 扩展坞 moves to #2.
  await app.press("Swap");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "显示器", "改 1", "¥3907", "+", "✕",
    "#2", "扩展坞", "改 0", "¥209", "+", "✕",
    "#3", "鼠标垫", "改 0", "¥59", "+", "✕",
    "共 3 项", "合计 ¥4175",
  ]);

  // Reverse: 鼠标垫 (#1), 扩展坞 (#2), 显示器 (#3, still 改 1).
  await app.press("Reverse");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "鼠标垫", "改 0", "¥59", "+", "✕",
    "#2", "扩展坞", "改 0", "¥209", "+", "✕",
    "#3", "显示器", "改 1", "¥3907", "+", "✕",
    "共 3 项", "合计 ¥4175",
  ]);

  // Tax+1: all nets & total update without losing 改 1.
  await app.press("Tax+1");
  expect(app.texts()).toEqual([
    ...head,
    "#1", "鼠标垫", "改 0", "¥60", "+", "✕",
    "#2", "扩展坞", "改 0", "¥210", "+", "✕",
    "#3", "显示器", "改 1", "¥3908", "+", "✕",
    "共 3 项", "合计 ¥4178",
  ]);
});
