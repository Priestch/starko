import { expect, open, test } from "nsh/test";

test("08A: alias feeds a derived chain", async () => {
  const app = await open("./Chain.js");
  expect(app.texts()).toEqual(["1", "+1"]);
  for (let count = 1; count <= 3; count++) {
    await app.press("+1");
    expect(app.texts()).toEqual([String(count * 2 + 1), "+1"]);
  }
});

test("08B: repeated reads share a derived value, let keeps its initial snapshot", async () => {
  const app = await open("./Shared.js");
  expect(app.texts()).toEqual(["6: 11", "+1"]);
  for (let count = 2; count <= 4; count++) {
    await app.press("+1");
    expect(app.texts()).toEqual([`${2 * (count * 2 + 1)}: 11`, "+1"]);
  }
});

test("08A: alias reads current state, derived reads previous render", async () => {
  const app = await open("./Timing.js");
  expect(app.texts()).toEqual(["0: 0, 0", "+1"]);
  for (let count = 1; count <= 3; count++) {
    const before = app.workCounts();
    await app.press("+1");
    expect(app.texts()).toEqual([`${count}: ${count}, ${count - 1}`, "+1"]);
    expect(app.workCounts().mountItems - before.mountItems).toBe(1);
  }
});
