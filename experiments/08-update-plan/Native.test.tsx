import { expect, open, test } from "nsh/test";

test("08C: either input triggers the group, unchanged differences stay put", async () => {
  const app = await open("./Intersection.js");
  const labels = ["Batch", "Both", "A", "B"];
  expect(app.texts()).toEqual(["Sum: 11", "Diff: 9", ...labels]);
  for (const [button, sum, diff, items] of [
    ["Batch", 14, 8, 2],
    ["Both", 16, 8, 1],
    ["A", 17, 7, 2],
    ["B", 18, 8, 2],
  ] as const) {
    const before = app.workCounts();
    await app.press(button);
    expect(app.texts()).toEqual([`Sum: ${sum}`, `Diff: ${diff}`, ...labels]);
    expect(app.workCounts().mountItems - before.mountItems).toBe(items);
  }
});

test("08C: keep event snapshots and gate both consumers on the derived value", async () => {
  const app = await open("./Retained.js");
  const labels = ["Batch", "Balance"];
  expect(app.texts()).toEqual(["Sum: 11", "Seen: 0", "Double: 22", ...labels]);
  await app.press("Batch");
  expect(app.texts()).toEqual(["Sum: 14", "Seen: 11", "Double: 28", ...labels]);
  const before = app.workCounts();
  await app.press("Balance");
  expect(app.texts()).toEqual(["Sum: 14", "Seen: 14", "Double: 28", ...labels]);
  expect(app.workCounts().mountItems - before.mountItems).toBe(1);
  await app.press("Batch");
  expect(app.texts()).toEqual(["Sum: 17", "Seen: 14", "Double: 34", ...labels]);
});
