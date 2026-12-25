import { expect, open, test } from "nsh/test";

for (const name of ["App", "Direct"]) {
  test(`Static state: ${name} isolates two counters`, async () => {
    const app = await open(`./${name}.js`);
    expect(app.texts()).toEqual(["A: 0", "A+1", "B: 0", "B+1"]);
    for (const [button, a, b] of [["A+1", 1, 0], ["B+1", 1, 1], ["A+1", 2, 1]] as const) {
      const before = app.workCounts();
      await app.press(button);
      expect(app.texts()).toEqual([`A: ${a}`, "A+1", `B: ${b}`, "B+1"]);
      expect(app.workCounts().mountItems - before.mountItems).toBe(1);
    }
    const second = await open(`./${name}.js`);
    expect(second.texts()).toEqual(["A: 0", "A+1", "B: 0", "B+1"]);
    expect(app.texts()).toEqual(["A: 2", "A+1", "B: 1", "B+1"]);
  });
}

test("Static state: parent and both children have their own count", async () => {
  const app = await open("./Shadow.js");
  for (const [button, p, a, b] of [["B+1", 7, 0, 1], ["Parent+1", 8, 0, 1], ["A+1", 8, 1, 1]] as const) {
    await app.press(button);
    expect(app.texts()).toEqual([`Parent: ${p}`, "Parent+1", `A: ${a}`, "A+1", `B: ${b}`, "B+1"]);
  }
});
