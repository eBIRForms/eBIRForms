// The entry the TIN box tests open (fields.test.tsx): TIN boxes that hold a text an older draft may have, a readout of the
// value each reports, and a plain box to leave them for. Tests only; nothing imports it.
import { mount, signal, View } from "nsh";
import { TextField, TinInput } from "./fields";
import { Text } from "./text";

function App() {
  const words = signal("TO FOLLOW");
  const dashes = signal("123-456-789-000");
  const long = signal("123456789000001234");
  const other = signal("");
  return (
    <View class="gap-2 p-3">
      <View class="flex-row flex-wrap gap-x-3">
        <Text variant="cap">{`Words: ${words() || "empty"}`}</Text>
        <Text variant="cap">{`Dashes: ${dashes() || "empty"}`}</Text>
        <Text variant="cap">{`Long: ${long() || "empty"}`}</Text>
      </View>
      <TextField label="Other" value={other()} onChange={(v) => other.set(v)} testID="t-other" />
      <TinInput label="Words" value={words()} onChange={(v) => words.set(v)} testID="t-words" />
      <TinInput label="Dashes" value={dashes()} onChange={(v) => dashes.set(v)} testID="t-dashes" />
      <TinInput label="Long" value={long()} onChange={(v) => long.set(v)} testID="t-long" />
    </View>
  );
}

mount(App);
