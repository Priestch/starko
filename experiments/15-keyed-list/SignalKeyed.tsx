// Benchmark-only Signal arm for Experiment 15: keyed Each with per-row local signal state.
import { Text, View, computed, mount, signal } from "nsh";
import { Button } from "nsh/base";

function row(id: string, name: string, price: number, qty: number) {
  return { id, name, price, qty: signal(qty) };
}
type Row = ReturnType<typeof row>;

const rows = signal<Row[]>([
  row("kb", "机械键盘", 399, 1),
  row("mon", "显示器", 1299, 2),
  row("pad", "鼠标垫", 49, 1),
]);
const tax = signal(10);
const total = computed(() => rows().reduce((acc, r) => acc + r.price * r.qty() + tax(), 0));

function KeyedItem(props: {
  item: () => Row;
  pos: () => number;
  onRemove: () => void;
}) {
  const { item, pos, onRemove } = props;
  const edits = signal(0);
  return (
    <View class="flex-row items-center gap-2 rounded-xl bg-card p-3">
      <Text class="w-8 font-bold">#{pos() + 1}</Text>
      <View class="flex-1">
        <Text class="font-bold">{item().name}</Text>
        <Text class="text-sm text-muted-foreground">改 {edits()}</Text>
      </View>
      <Text class="font-bold">¥{item().price * item().qty() + tax()}</Text>
      <Button
        class="rounded-lg bg-primary px-3 py-2"
        onPress={() => {
          edits.update(e => e + 1);
          item().qty.update(q => q + 1);
        }}
      >+</Button>
      <Button class="rounded-lg bg-primary px-3 py-2" onPress={onRemove}>✕</Button>
    </View>
  );
}

function App() {
  return (
    <View class="flex-1 justify-center gap-4 bg-background p-6">
      <View class="items-center gap-1">
        <Text class="text-center text-2xl font-bold">实验 15 · Keyed 列表与身份迁移</Text>
        <Text class="text-sm text-muted-foreground">组件状态随 key 迁移，位置变更仅刷新下标</Text>
      </View>

      <View class="flex-row gap-2">
        <Button
          class="flex-1 rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set([rows()[1], rows()[0], ...rows().slice(2)])}
        >Swap</Button>
        <Button
          class="flex-1 rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set([row("hub", "扩展坞", 199, 1), ...rows()])}
        >Prepend</Button>
        <Button
          class="flex-1 rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set([rows()[2], rows()[1], rows()[0]])}
        >Reverse</Button>
        <Button
          class="flex-1 rounded-lg bg-primary px-3 py-2"
          onPress={() => tax.update(t => t + 1)}
        >Tax+1</Button>
      </View>

      <Each of={rows()} key={r => r.id}>
        {(item, index) => (
          <KeyedItem
            item={item}
            pos={index}
            onRemove={() => rows.set(rows().filter((_, j) => j !== index()))}
          />
        )}
      </Each>

      <View class="flex-row items-center justify-between rounded-xl bg-muted p-4">
        <Text class="text-muted-foreground">共 {rows().length} 项</Text>
        <Text class="text-xl font-bold">合计 ¥{total()}</Text>
      </View>
    </View>
  );
}

mount(App);
