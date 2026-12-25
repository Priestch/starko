import { expect, open, test } from "nsh/test";

for (const name of ["App", "Direct"]) {
  test(`Forwarding: ${name} updates the leaf`, async () => {
    const app = await open(`./${name}.js`);
    expect(app.texts()).toEqual(["+1", "0"]);
    await app.press("+1");
    expect(app.texts()).toEqual(["+1", "1"]);
  });
}

test("Forwarding: two independent uses of one chain", async () => {
  const app = await open("./Pair.js");
  expect(app.texts()).toEqual(["A+1", "0", "B+1", "100"]);
  await app.press("A+1");
  expect(app.texts()).toEqual(["A+1", "1", "B+1", "100"]);
  await app.press("B+1");
  expect(app.texts()).toEqual(["A+1", "1", "B+1", "101"]);
  await app.press("A+1");
  expect(app.texts()).toEqual(["A+1", "2", "B+1", "101"]);
});
