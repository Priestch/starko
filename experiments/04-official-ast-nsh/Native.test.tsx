import { expect, open, test } from "nsh/test";

test("Marko AST: count and doubled stay in sync", async () => {
  const app = await open("./App.js");
  expect(app.texts()).toEqual(["Count: 0", "Doubled: 0", "+1"]);
  for (let i = 1; i <= 11; i++) {
    await app.press("+1");
    expect(app.texts()).toEqual([`Count: ${i}`, `Doubled: ${2 * i}`, "+1"]);
  }
});

test("Marko AST: reverse-order writes, chained const and handler snapshot", async () => {
  const app = await open("./Batch.js");
  expect(app.texts()).toEqual(["Now: 0, total: 0", "Seen: 0", "Batch", "Offset"]);
  await app.press("Batch");
  expect(app.texts()).toEqual(["Now: 2, total: 5", "Seen: 0", "Batch", "Offset"]);
  await app.press("Batch");
  expect(app.texts()).toEqual(["Now: 4, total: 10", "Seen: 4", "Batch", "Offset"]);
  await app.press("Offset");
  expect(app.texts()).toEqual(["Now: 4, total: 11", "Seen: 4", "Batch", "Offset"]);
});
