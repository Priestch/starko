import { expect, open, test } from "nsh/test";

const header = ["Marko → Rust → NSH", "实验 09 · 官方 AST 统一前端"];

test("09: shadowed rows keep current handlers, captured labels and ordered derived values", async () => {
  const app = await open("./Mixed.js");
  expect(app.texts()).toEqual([
    ...header, "A: 0", "A+1", "Rows: 2, selected: 0", "Toggle", "Add 3", "Swap", "Pick 1 (0)", "Pick 2 (1)",
  ]);
  await app.press("Pick 2 (1)");
  expect(app.texts().slice(-3)).toEqual(["Pick 1 (0)", "Pick 2 (1)", "Selected 2 of 2"]);
  await app.press("Add 3");
  expect(app.texts()).toEqual([
    ...header, "A: 0", "A+1", "Rows: 3, selected: 2", "Toggle", "Add 4", "Swap",
    "Set 1 (0)", "Set 2 (1)", "Selected 2 of 3", "Set 3 (2)",
  ]);
  await app.press("Swap");
  expect(app.texts().slice(-3)).toEqual(["Set 2 (0)", "Selected 2 of 2", "Set 1 (1)"]);
  await app.press("Set 1 (1)");
  expect(app.texts()[4]).toBe("Rows: 2, selected: 1");
  expect(app.texts().slice(-3)).toEqual(["Set 2 (0)", "Set 1 (1)", "Selected 1 of 2"]);
});

test("09: fixed component survives hidden edits; remounted rows see current outer state", async () => {
  const app = await open("./Mixed.js");
  await app.press("Pick 1 (0)");
  await app.press("Toggle");
  await app.press("Add 3");
  await app.press("A+1");
  expect(app.texts()).toEqual([...header, "A: 1", "A+1", "Rows: 3, selected: 1", "Toggle", "Add 4", "Swap"]);
  await app.press("Toggle");
  expect(app.texts().slice(-4)).toEqual(["Set 1 (0)", "Selected 1 of 3", "Set 2 (1)", "Set 3 (2)"]);
  await app.press("Set 3 (2)");
  expect(app.texts()[2]).toBe("A: 1");
  expect(app.texts().at(-1)).toBe("Selected 3 of 3");
});
