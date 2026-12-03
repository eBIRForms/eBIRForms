// The entry the readRef tests open (readref.test.tsx): one money box whose pre-close read a button invokes, as the
// page's flush before quit does, with readouts of the value it reports and how often. Tests only; nothing imports it.
import { mount, signal, View } from "nsh";
import { AppButton } from "./buttons";
import { MoneyInput } from "./fields";
import { Text } from "./text";

function App() {
  const amount = signal("1234.56");
  const reports = signal(0);
  let read: (() => void) | undefined;
  return (
    <View class="gap-2 p-3">
      <Text variant="cap">{`Amount: ${amount() || "empty"}`}</Text>
      <Text variant="cap">{`Reports: ${reports()}`}</Text>
      <MoneyInput
        width={140}
        label="Amount"
        value={amount()}
        onChange={(v) => {
          amount.set(v);
          reports.update((n) => n + 1);
        }}
        readRef={(r) => (read = r)}
        testID="rr-amount"
      />
      <AppButton label="Read" size="sm" testID="rr-read" onPress={() => read?.()} />
    </View>
  );
}

mount(App);
