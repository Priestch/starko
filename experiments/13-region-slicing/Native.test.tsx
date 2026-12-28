import { expect, open, test } from "nsh/test";

const head = [
  "实验 13 · 区域内细粒度更新",
  "位掩码切片与编译税消减",
  "Tax+1", "Select 1", "Add", "Edit 0", "Toggle",
];

test("13: sliced region updates tax, selection, items and local state independently", async () => {
  const app = await open("./Slice.js");
  expect(app.texts()).toEqual([
    ...head,
    "共 2 项",
    "键盘", "赞 0", "+赞", "含税 ¥409", "已选中",
    "鼠标", "赞 0", "+赞", "含税 ¥139",
  ]);

  await app.press("+赞 >> nth=0");
  await app.press("Tax+1");
  expect(app.texts()).toEqual([
    ...head,
    "共 2 项",
    "键盘", "赞 1", "+赞", "含税 ¥410", "已选中",
    "鼠标", "赞 0", "+赞", "含税 ¥140",
  ]);

  await app.press("Select 1");
  expect(app.texts()).toEqual([
    ...head,
    "共 2 项",
    "键盘", "赞 1", "+赞", "含税 ¥410",
    "鼠标", "赞 0", "+赞", "含税 ¥140", "已选中",
  ]);

  await app.press("Add");
  expect(app.texts()).toEqual([
    ...head,
    "共 3 项",
    "键盘", "赞 1", "+赞", "含税 ¥410",
    "鼠标", "赞 0", "+赞", "含税 ¥140", "已选中",
    "线材", "赞 0", "+赞", "含税 ¥60",
  ]);

  // Editing row 0 updates its badge and taxed price while preserving local likes=1.
  await app.press("Edit 0");
  expect(app.texts()).toEqual([
    ...head,
    "共 3 项",
    "客制化键盘", "赞 1", "+赞", "含税 ¥610",
    "鼠标", "赞 0", "+赞", "含税 ¥140", "已选中",
    "线材", "赞 0", "+赞", "含税 ¥60",
  ]);

  // Toggling the branch off and back on resets row-local likes while keeping latest outer state.
  await app.press("Toggle");
  expect(app.texts()).toEqual(head);
  await app.press("Toggle");
  expect(app.texts()).toEqual([
    ...head,
    "共 3 项",
    "客制化键盘", "赞 0", "+赞", "含税 ¥610",
    "鼠标", "赞 0", "+赞", "含税 ¥140", "已选中",
    "线材", "赞 0", "+赞", "含税 ¥60",
  ]);
});
