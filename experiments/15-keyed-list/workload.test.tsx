import { expect, open, test } from "nsh/test";

const arms = [
  ["Signal", "./SignalKeyed.tsx"],
  ["Compiled", "./KeyedCart.js"],
] as const;

const script = [
  { label: "mount", presses: [] as string[] },
  { label: "+ row1", presses: ["+ >> nth=1"] },
  { label: "remove row0", presses: ["✕ >> nth=0"] },
  { label: "prepend", presses: ["Prepend"] },
  { label: "swap", presses: ["Swap"] },
  { label: "reverse", presses: ["Reverse"] },
  { label: "tax+1", presses: ["Tax+1"] },
];

test("15: keyed Signal and Compiled carts stay behaviorally identical", async () => {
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

test("15: deterministic keyed work counts per interaction", async () => {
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
    console.log(`[15] ${step.label.padEnd(11)}` + arms.map(([name]) => ` ${name}:${table[name][i]}`).join(""));
  }
});
