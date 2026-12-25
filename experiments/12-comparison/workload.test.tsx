import { expect, open, test } from "nsh/test";

// Stage 12: the same cart through three pipelines. Fairness first: every
// step asserts the three apps render byte-identical text lists, then the
// deterministic work counts are recorded per interaction.
const arms = [
  ["Signal", "./SignalCart.tsx"],
  ["Hand", "./CartHand.js"],
  ["Compiled", "../11-shopping-cart/Cart.js"],
] as const;

// Each step: presses applied in order, then a snapshot of the texts.
const script = [
  { label: "mount", presses: [] as string[] },
  { label: "+row0 x1", presses: ["+ >> nth=0"] },
  { label: "+row0 x5", presses: Array(5).fill("+ >> nth=0") },
  { label: "-row0 x1", presses: ["− >> nth=0"] },
  { label: "remove row0", presses: ["✕ >> nth=0"] },
  { label: "add item", presses: ["加一件鼠标垫"] },
  { label: "clear all", presses: ["✕ >> nth=0", "✕ >> nth=0"] },
  { label: "re-add", presses: ["加一件鼠标垫"] },
];

const empty = ["实验 11 · 购物车", "对象、派生总额与每行组件", "购物车空空如也", "共 0 件", "合计 ¥0", "加一件鼠标垫"];

test("12: three carts stay behaviorally identical through the whole script", async () => {
  const apps = await Promise.all(arms.map(([, entry]) => open(entry)));
  const traces: string[][][] = arms.map(() => []);
  for (const step of script) {
    const texts: string[][] = [];
    for (let a = 0; a < apps.length; a++) {
      for (const press of step.presses) await apps[a].press(press);
      texts.push(apps[a].texts());
      traces[a].push(apps[a].texts());
    }
    expect(texts[1]).toEqual(texts[0]);
    expect(texts[2]).toEqual(texts[0]);
  }
  expect(traces[0].at(-1)).toEqual(["实验 11 · 购物车", "对象、派生总额与每行组件", "鼠标垫", "¥49 × 1", "¥49", "+", "−", "✕", "共 1 件", "合计 ¥49", "加一件鼠标垫"]);
  // The empty state was visited in the middle of the script.
  expect(traces[0][6]).toEqual(empty);
});

test("12: deterministic work counts per interaction", async () => {
  const table: Record<string, string[]> = {};
  for (const [name, entry] of arms) {
    const app = await open(entry);
    // Mount work is absolute; the rest are per-step deltas.
    const mount = app.workCounts();
    table[name] = [
      `${mount.ops}/${mount.commits}/${mount.mountItems}/${mount.layouts}/${mount.textMeasures}`,
    ];
    for (const step of script.slice(1)) {
      const before = app.workCounts();
      for (const press of step.presses) await app.press(press);
      const after = app.workCounts();
      const d = (k: keyof typeof after) => after[k] - before[k];
      table[name].push(`${d("ops")}/${d("commits")}/${d("mountItems")}/${d("layouts")}/${d("textMeasures")}`);
    }
  }
  for (const [i, step] of script.entries()) {
    console.log(`[12] ${step.label.padEnd(11)}` + arms.map(([name]) => ` ${name}:${table[name][i]}`).join(""));
  }
});
