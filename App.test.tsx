import { expect, open, test } from "nsh/test";

// Same interactions, same input templates, three compilation paths.
for (const [compiler, counter, flow] of [
  ["JS", "./App.tsx", "./ControlFlow.js"],
  ["Rust", "./RustCounter.js", "./RustControlFlow.js"],
  ["Official", "./experiments/09-control-flow/Counter.js", "./experiments/09-control-flow/ControlFlow.js"],
] as const) {
  test(`${compiler}: counter updates the existing label`, async () => {
    const app = await open(counter);
    expect(app.texts()).toEqual(["Count: 0", "+1"]);
    await app.press("+1");
    expect(app.texts()).toEqual(["Count: 1", "+1"]);
    for (let i = 0; i < 10; i++) await app.press("+1");
    expect(app.texts()).toEqual(["Count: 11", "+1"]);
  });

  test(`${compiler}: if removes and restores nested rows with the latest state`, async () => {
    const app = await open(flow);
    expect(app.texts().slice(-6)).toEqual(["Rows: 2", "0: 1", "Pick 1", "1: 2", "Pick 2", "End"]);
    await app.press("Toggle");
    expect(app.texts()).toEqual(["Count: 0", "+2", "Toggle", "Add", "Remove", "Swap", "End"]);
    await app.press("Add");
    await app.press("+2");
    expect(app.texts()[0]).toBe("Count: 2");
    expect(app.texts()).not.toContain("Selected");
    await app.press("Toggle");
    expect(app.texts().slice(-9)).toEqual(["Rows: 3", "0: 1", "Pick 1", "1: 2", "Pick 2", "Selected", "2: 3", "Pick 3", "End"]);
  });

  test(`${compiler}: nested if moves selection between live rows and survives remounts`, async () => {
    const app = await open(flow);
    await app.press("+2");
    expect(app.texts()[0]).toBe("Count: 2");
    expect(app.texts().slice(-3)).toEqual(["Pick 2", "Selected", "End"]);
    await app.press("Add");
    for (let i = 0; i < 3; i++) {
      await app.press("Pick 3");
      expect(app.texts().slice(-8)).toEqual([
        "0: 1", "Pick 1", "1: 2", "Pick 2", "2: 3", "Pick 3", "Selected", "End",
      ]);
      await app.press("Toggle");
      expect(app.texts()).not.toContain("Pick 3");
      await app.press("Toggle");
      await app.press("Pick 1");
      expect(app.texts().slice(-8)).toEqual([
        "0: 1", "Pick 1", "Selected", "1: 2", "Pick 2", "2: 3", "Pick 3", "End",
      ]);
    }
  });

  test(`${compiler}: for reuses positions, updates handlers and handles an empty list`, async () => {
    const app = await open(flow);
    await app.press("Swap");
    await app.press("Pick 2");
    expect(app.texts()[0]).toBe("Count: 2");
    expect(app.texts().slice(-6)).toEqual(["0: 2", "Pick 2", "Selected", "1: 1", "Pick 1", "End"]);
    await app.press("Remove");
    await app.press("Remove");
    expect(app.texts().slice(-2)).toEqual(["Rows: 0", "End"]);
    expect(app.texts()).not.toContain("Selected");
    await app.press("Add");
    expect(app.texts().slice(-4)).toEqual(["Rows: 1", "0: 1", "Pick 1", "End"]);
  });
}
