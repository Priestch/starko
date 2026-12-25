import { expect, open, test } from "nsh/test";

test("10: branch instances reset on remount while the fixed instance keeps state", async () => {
  const app = await open("./Lifecycle.js");
  const head = ["实验 10 · 动态组件生命周期", "分支内实例随行销毁，重开重置；固定实例不受影响"];
  expect(app.texts()).toEqual([
    ...head, "开关次数：0", "Toggle",
    "A: 0", "A+1", "B: 0", "B+1",
    "固定实例", "Fixed: 0", "Fixed+1",
  ]);

  await app.press("A+1");
  await app.press("A+1");
  await app.press("B+1");
  await app.press("Fixed+1");
  expect(app.texts()).toEqual([
    ...head, "开关次数：0", "Toggle",
    "A: 2", "A+1", "B: 1", "B+1",
    "固定实例", "Fixed: 1", "Fixed+1",
  ]);

  await app.press("Toggle");
  expect(app.texts()).toEqual([...head, "开关次数：1", "Toggle", "固定实例", "Fixed: 1", "Fixed+1"]);

  await app.press("Toggle");
  expect(app.texts()).toEqual([
    ...head, "开关次数：2", "Toggle",
    "A: 0", "A+1", "B: 0", "B+1",
    "固定实例", "Fixed: 1", "Fixed+1",
  ]);

  await app.press("B+1");
  expect(app.texts()).toEqual([
    ...head, "开关次数：2", "Toggle",
    "A: 0", "A+1", "B: 1", "B+1",
    "固定实例", "Fixed: 1", "Fixed+1",
  ]);
});

test("10: each row owns its instance state, positionally", async () => {
  const app = await open("./Rows.js");
  const head = ["实验 10 · 每行独立实例", "状态属于行，不属于数据"];
  const controls = ["Add row", "Remove row", "Swap"];
  expect(app.texts()).toEqual([
    ...head, ...controls,
    "1", "Card: 0", "Card+1",
    "2", "Card: 0", "Card+1",
  ]);

  await app.press("Card+1 >> nth=0");
  expect(app.texts()).toEqual([
    ...head, ...controls,
    "1", "Card: 1", "Card+1",
    "2", "Card: 0", "Card+1",
  ]);

  await app.press("Add row");
  expect(app.texts()).toEqual([
    ...head, ...controls,
    "1", "Card: 1", "Card+1",
    "2", "Card: 0", "Card+1",
    "3", "Card: 0", "Card+1",
  ]);

  await app.press("Swap");
  expect(app.texts()).toEqual([
    ...head, ...controls,
    "2", "Card: 1", "Card+1",
    "1", "Card: 0", "Card+1",
  ]);

  await app.press("Remove row");
  expect(app.texts()).toEqual([
    ...head, ...controls,
    "2", "Card: 1", "Card+1",
  ]);
});
