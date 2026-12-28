// Benchmark-only Signal arm for Experiment 16: 200-row keyed list.
import { Text, View, computed, mount, signal } from "nsh";
import { Button } from "nsh/base";

function makeRow(id: number, price = 10 + (id % 50)) {
  return { id, name: `Item ${id}`, price, qty: signal(1) };
}
type Row = ReturnType<typeof makeRow>;

const rows = signal<Row[]>(Array.from({ length: 200 }, (_, id) => makeRow(id)));
const tax = signal(10);
const onlyHigh = signal(false);
let nextId = 200;

const visible = computed(() => (onlyHigh() ? rows().filter(r => r.price >= 40) : rows()));
const total = computed(() => visible().reduce((acc, r) => acc + r.price * r.qty() + tax(), 0));

function ScaleRow(props: {
  item: () => Row;
  pos: () => number;
  onRemove: () => void;
}) {
  const { item, pos, onRemove } = props;
  const edits = signal(0);
  return (
    <View class="flex-row items-center gap-2 rounded-xl bg-card p-3">
      <Text class="w-10 font-bold">#{pos() + 1}</Text>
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
    <View class="flex-1 gap-3 bg-background p-4">
      <View class="items-center gap-1">
        <Text class="text-center text-xl font-bold">实验 16 · 200 行规模基准</Text>
        <Text class="text-sm text-muted-foreground">共 {visible().length} 项 · 合计 ¥{total()}</Text>
      </View>

      <View class="flex-row flex-wrap gap-2">
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => rows()[100].qty.update(q => q + 1)}
        >EditMid</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => tax.update(t => t + 1)}
        >Tax+1</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => {
            const cur = rows();
            rows.set([cur[cur.length - 1], ...cur.slice(1, cur.length - 1), cur[0]]);
          }}
        >SwapEnds</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set([makeRow(nextId++, 55), ...rows()])}
        >Prepend</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => onlyHigh.update(v => !v)}
        >Filter</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set([])}
        >Clear</Button>
        <Button
          class="rounded-lg bg-primary px-3 py-2"
          onPress={() => rows.set(Array.from({ length: 200 }, (_, id) => makeRow(id)))}
        >Rebuild</Button>
      </View>

      <Each of={visible()} key={r => r.id}>
        {(item, index) => (
          <ScaleRow
            item={item}
            pos={index}
            onRemove={() => rows.set(rows().filter(r => r.id !== item().id))}
          />
        )}
      </Each>
    </View>
  );
}

mount(App);
