// Arm C of experiment 12: the same cart, hand-written against the very static
// primitives the compiler targets. No update pass, no derived slots: a human
// fuses what the compiler keeps separate. This is the "hand ceiling" arm.
import { mount } from 'nsh';
import { element, prop, insert, text } from 'nsh:rt';
import { queue, writeText, region, reconcile, discard } from '../../nsh-marko-rt.js';

function makeItems() {
  return [
    { name: "机械键盘", price: 399, qty: 1 },
    { name: "显示器", price: 1299, qty: 2 },
  ];
}

function setItems(scope, value) {
  if (Object.is(scope[0], value)) return;
  scope[0] = value;
  queue(scope, writeRoot);
}

// One flush entry: footer texts, the empty branch and the rows all hang off
// items, so one function covers them in a fixed order.
function writeRoot(scope) {
  const items = scope[0];
  writeText(scope, 10, "" + "共 " + items.length + " 件");
  writeText(scope, 13, "" + "合计 ¥" + items.reduce((acc, it) => acc + it.price * it.qty, 0));
  reconcile(scope, 20, items.length === 0 ? [true] : [], createEmpty, updateEmpty, dropEmpty, false);
  reconcile(scope, 23, items, createRow, updateRow, dropRow, false);
}

function updateRow(scope) {
  const it = scope[1]; // reconcile refreshed this row's item already
  writeText(scope, 4, "" + it.name);
  writeText(scope, 7, "" + "¥" + it.price + " × " + it.qty);
  writeText(scope, 10, "" + "¥" + (it.price * it.qty));
}

function replaceRow(scope, edit) {
  const root = scope[0]; // the rows region hangs directly off the root scope
  const items = root[0];
  const i = scope[2];
  setItems(root, [
    ...items.slice(0, i),
    edit(items[i]),
    ...items.slice(i + 1, items.length),
  ]);
}

// A button is a view (role) + a Text host + the raw text child. Static
// labels skip writeText's last-string slot: they never change.
function button(scope, slot, label, onPress) {
  scope[slot] = element('view');
  prop(scope[slot], 'class', "rounded-lg bg-primary px-3 py-2");
  prop(scope[slot], 'role', 'button');
  prop(scope[slot], 'onPress', onPress);
  scope[slot + 1] = element('text');
  scope[slot + 2] = text(label);
  insert(scope[slot + 1], scope[slot + 2]);
  insert(scope[slot], scope[slot + 1]);
}

function createRow(scope, parent, before) {
  scope[3] = element('view');
  prop(scope[3], 'class', "flex-row items-center gap-2 rounded-xl bg-card p-3");
  scope[4] = element('text');
  prop(scope[4], 'class', "font-bold");
  scope[7] = element('text');
  prop(scope[7], 'class', "text-sm text-muted-foreground");
  insert(scope[3], scope[4]);
  insert(scope[3], scope[7]);
  scope[10] = element('text');
  prop(scope[10], 'class', "font-bold");
  insert(scope[3], scope[10]);
  button(scope, 13, "+", () => replaceRow(scope, it => ({ ...it, qty: it.qty + 1 })));
  button(scope, 17, "−", () => replaceRow(scope, it => ({ ...it, qty: it.qty - 1 })));
  button(scope, 21, "✕", () => {
    const root = scope[0];
    const items = root[0];
    const i = scope[2];
    setItems(root, [...items.slice(0, i), ...items.slice(i + 1, items.length)]);
  });
  insert(scope[3], scope[13]);
  insert(scope[3], scope[17]);
  insert(scope[3], scope[21]);
  updateRow(scope);
  insert(parent, scope[3], before);
}

function dropRow(scope) {  discard(scope[3]);
  scope.length = 0;
}

function createEmpty(scope, parent, before) {
  scope[3] = element('text');
  prop(scope[3], 'class', "self-center text-muted-foreground");
  writeText(scope, 3, "" + "购物车空空如也");
  insert(parent, scope[3], before);
}

function updateEmpty() {}

function dropEmpty(scope) {
  discard(scope[3]);
  scope.length = 0;
}

function App() {
  const scope = new Array(26);
  scope[0] = makeItems();
  scope[1] = element('view');
  prop(scope[1], 'class', "flex-1 justify-center gap-4 bg-background p-6");
  scope[2] = element('view');
  prop(scope[2], 'class', "items-center gap-1");
  scope[3] = element('text');
  prop(scope[3], 'class', "text-center text-2xl font-bold");
  writeText(scope, 3, "" + "实验 11 · 购物车");
  scope[6] = element('text');
  prop(scope[6], 'class', "text-sm text-muted-foreground");
  writeText(scope, 6, "" + "对象、派生总额与每行组件");
  insert(scope[2], scope[3]);
  insert(scope[2], scope[6]);
  insert(scope[1], scope[2]);
  region(scope, 20, scope[1]);
  region(scope, 23, scope[1]);
  scope[9] = element('view');
  prop(scope[9], 'class', "flex-row items-center justify-between rounded-xl bg-muted p-4");
  scope[10] = element('text');
  prop(scope[10], 'class', "text-muted-foreground");
  scope[13] = element('text');
  prop(scope[13], 'class', "text-xl font-bold");
  insert(scope[9], scope[10]);
  insert(scope[9], scope[13]);
  insert(scope[1], scope[9]);
  button(scope, 16, "加一件鼠标垫", () => {
    setItems(scope, [...scope[0], { name: "鼠标垫", price: 49, qty: 1 }]);
  });
  prop(scope[16], 'class', "self-center rounded-lg bg-primary px-4 py-2");
  insert(scope[1], scope[16]);
  writeRoot(scope);
  return scope[1];
}

mount(App);
