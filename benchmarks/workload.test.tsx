// Release-mode workload benchmark for the existing static compiler output.
// It reads NSH work counts (ops / commits / mountItems / layouts / textMeasures),
// never wall-clock time or memory. Every case reports three phases separately:
//   mount (reading right after open) -> warmup W presses -> fixed N presses.
// The counts depend only on the app and the steps, so a later run on the same
// nsh build must reproduce the numbers recorded in benchmarks/README.md.
import { expect, open, test } from "nsh/test";

type Counts = {
  ops: number;
  commits: number;
  mountItems: number;
  layouts: number;
  textMeasures: number;
};
const KEYS = ["ops", "commits", "mountItems", "layouts", "textMeasures"] as const;
const ZERO: Counts = { ops: 0, commits: 0, mountItems: 0, layouts: 0, textMeasures: 0 };

// Prints each counter's phase delta; the number in parentheses is the delta per update.
function report(label: string, before: Counts, after: Counts, updates: number): void {
  const cells = KEYS.map((key) => {
    const delta = after[key] - before[key];
    return `${key}=${delta}(${(delta / updates).toFixed(2)}/u)`;
  });
  console.log(`[bench] ${label}: ${cells.join(" ")}`);
}

function diff(before: Counts, after: Counts, key: (typeof KEYS)[number]): number {
  return after[key] - before[key];
}

// --- Single counter: JS baseline (App.tsx side-effect imports App.js) vs RustCounter.js ---
const W = 3; // warmup presses, reported but excluded from the fixed phase
const N = 6; // measured presses; count stays single-digit so text width never changes
for (const [compiler, entry] of [
  ["JS", "../App.tsx"],
  ["Rust", "../RustCounter.js"],
] as const) {
  test(`bench single counter: ${compiler}`, async () => {
    const app = await open(entry);
    expect(app.texts()).toEqual(["Count: 0", "+1"]);
    const mounted = app.workCounts();
    report(`${compiler} mount`, ZERO, mounted, 1);

    for (let i = 1; i <= W; i++) await app.press("+1");
    expect(app.texts()).toEqual([`Count: ${W}`, "+1"]);
    report(`${compiler} warmup x${W}`, mounted, app.workCounts(), W);

    const before = app.workCounts();
    for (let i = 1; i <= N; i++) await app.press("+1");
    const after = app.workCounts();
    expect(app.texts()).toEqual([`Count: ${W + N}`, "+1"]);
    report(`${compiler} fixed x${N}`, before, after, N);
    // One visible text change per press: exactly one commit and one mount item.
    expect(diff(before, after, "commits")).toBe(N);
    expect(diff(before, after, "mountItems")).toBe(N);

    // 9 -> 10 changes the text width, a different workload; keep it out of the fixed phase.
    const beforeDigit = app.workCounts();
    await app.press("+1");
    expect(app.texts()).toEqual(["Count: 10", "+1"]);
    report(`${compiler} digit 9->10`, beforeDigit, app.workCounts(), 1);
  });
}

// --- Dual instances: experiments/06-static-state App.js (static state component) vs Direct.js ---
const DN = 6;
for (const name of ["App", "Direct"]) {
  test(`bench dual counter: ${name}`, async () => {
    const app = await open(`../experiments/06-static-state/${name}.js`);
    expect(app.texts()).toEqual(["A: 0", "A+1", "B: 0", "B+1"]);
    const mounted = app.workCounts();
    report(`${name} mount`, ZERO, mounted, 1);

    await app.press("A+1");
    await app.press("B+1");
    expect(app.texts()).toEqual(["A: 1", "A+1", "B: 1", "B+1"]);
    report(`${name} warmup x2`, mounted, app.workCounts(), 2);

    let before = app.workCounts();
    for (let i = 0; i < DN; i++) await app.press("A+1");
    let after = app.workCounts();
    expect(app.texts()).toEqual([`A: ${1 + DN}`, "A+1", "B: 1", "B+1"]);
    report(`${name} A+1 x${DN}`, before, after, DN);
    expect(diff(before, after, "commits")).toBe(DN);
    expect(diff(before, after, "mountItems")).toBe(DN);

    before = app.workCounts();
    for (let i = 0; i < DN; i++) await app.press("B+1");
    after = app.workCounts();
    expect(app.texts()).toEqual([`A: ${1 + DN}`, "A+1", `B: ${1 + DN}`, "B+1"]);
    report(`${name} B+1 x${DN}`, before, after, DN);
    expect(diff(before, after, "commits")).toBe(DN);
    expect(diff(before, after, "mountItems")).toBe(DN);
  });
}

// --- Optional: experiments/04-official-ast-nsh Batch.js (reverse-order writes, const chain) ---
test("bench batch: Batch.js", async () => {
  const app = await open("../experiments/04-official-ast-nsh/Batch.js");
  expect(app.texts()).toEqual(["Now: 0, total: 0", "Seen: 0", "Batch", "Offset"]);
  const mounted = app.workCounts();
  report("Batch mount", ZERO, mounted, 1);

  await app.press("Batch");
  expect(app.texts()).toEqual(["Now: 2, total: 5", "Seen: 0", "Batch", "Offset"]);
  report("Batch warmup x1", mounted, app.workCounts(), 1);

  const BN = 5;
  const before = app.workCounts();
  for (let k = 2; k <= 1 + BN; k++) {
    await app.press("Batch");
    // Each press adds two to count and one to offset. Seen reads the previous doubled.
    expect(app.texts()).toEqual([
      `Now: ${2 * k}, total: ${5 * k}`, `Seen: ${4 * (k - 1)}`, "Batch", "Offset",
    ]);
  }
  const after = app.workCounts();
  report(`Batch fixed x${BN}`, before, after, BN);
  expect(diff(before, after, "commits")).toBe(BN);
  expect(diff(before, after, "mountItems")).toBe(2 * BN);
});
