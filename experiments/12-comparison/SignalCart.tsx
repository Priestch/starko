// Arm A of experiment 12: the same cart as the compiled one, written the
// idiomatic NSH way — signals, computed, the global If/Each. This file is
// benchmark-only: the lab's own runtime and generated code never use signals.
import { Text, View, computed, mount, signal } from "nsh";
import { Button } from "nsh/base";

function row(name: string, price: number, qty: number) {
  return { name, price, qty: signal(qty) };
}
type Row = ReturnType<typeof row>;

const rows = signal<Row[]>([row("机械键盘", 399, 1), row("显示器", 1299, 2)]);

const count = computed(() => rows().length);
const total = computed(() => rows().reduce((acc, r) => acc + r.price * r.qty(), 0));

function CartItem(props: { item: () => Row; onRemove: () => void }) {
  // The accessor is read inside each expression: a component body runs once,
  // its expressions re-run when the row's item (key="index") or qty changes.
  const { item, onRemove } = props;
  return (
    <View class="flex-row items-center gap-2 rounded-xl bg-card p-3">
      <View class="flex-1">
        <Text class="font-bold">{item().name}</Text>
        <Text class="text-sm text-muted-foreground">¥{item().price} × {item().qty()}</Text>
      </View>
      <Text class="font-bold">¥{item().price * item().qty()}</Text>
      <Button class="rounded-lg bg-primary px-3 py-2" onPress={() => item().qty.update(q => q + 1)}>+</Button>
      <Button class="rounded-lg bg-primary px-3 py-2" onPress={() => item().qty.update(q => q - 1)}>−</Button>
      <Button class="rounded-lg bg-primary px-3 py-2" onPress={onRemove}>✕</Button>
    </View>
  );
}

function App() {
  return (
    <View class="flex-1 justify-center gap-4 bg-background p-6">
      <View class="items-center gap-1">
        <Text class="text-center text-2xl font-bold">实验 11 · 购物车</Text>
        <Text class="text-sm text-muted-foreground">对象、派生总额与每行组件</Text>
      </View>

      <If when={rows().length === 0}>
        <Text class="self-center text-muted-foreground">购物车空空如也</Text>
      </If>

      <Each of={rows()} key="index">
        {(item, index) => (
          <CartItem
            item={item}
            onRemove={() => rows.set(rows().filter((_, j) => j !== index()))}
          />
        )}
      </Each>

      <View class="flex-row items-center justify-between rounded-xl bg-muted p-4">
        <Text class="text-muted-foreground">共 {count()} 件</Text>
        <Text class="text-xl font-bold">合计 ¥{total()}</Text>
      </View>

      <Button
        class="self-center rounded-lg bg-primary px-4 py-2"
        onPress={() => rows.set([...rows(), row("鼠标垫", 49, 1)])}
      >
        加一件鼠标垫
      </Button>
    </View>
  );
}

mount(App);
