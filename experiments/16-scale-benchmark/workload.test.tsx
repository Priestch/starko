import { expect, open, test } from "nsh/test";

const arms = [
  ["Signal", "./Signal200.tsx"],
  ["Compiled", "./Scale200.js"],
] as const;

const script = [
  { label: "mount", presses: [] as string[] },
  { label: "+ row0", presses: ["+ >> nth=0"] },
  { label: "EditMid", presses: ["EditMid"] },
  { label: "Tax+1", presses: ["Tax+1"] },
  { label: "SwapEnds", presses: ["SwapEnds"] },
  { label: "Prepend", presses: ["Prepend"] },
  { label: "Filter on", presses: ["Filter"] },
  { label: "Filter off", presses: ["Filter"] },
  { label: "Clear", presses: ["Clear"] },
  { label: "Rebuild", presses: ["Rebuild"] },
];

test("16: 200-row Signal and Compiled apps stay behaviorally identical", async () => {
  const apps = await Promise.all(arms.map(([, entry]) => open(entry)));
  for (const step of script) {
    const texts: string[][] = [];
    for (let a = 0; a < apps.length; a++) {
      for (const press of step.presses) await apps[a].press(press);
      texts.push(apps[a].texts());
    }
    expect(texts[1]).toEqual(texts[0]);
  }
});

test("16: deterministic 200-row work counts per interaction", async () => {
  const table: Record<string, string[]> = {};
  for (const [name, entry] of arms) {
    const app = await open(entry);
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
    console.log(`[16] ${step.label.padEnd(11)}` + arms.map(([name]) => ` ${name}:${table[name][i]}`).join(""));
  }
});
