// The entry the whole-box tests open (fields.test.tsx): one amount or percent box for each way an official box takes a point or a
// minus, a readout of the value each reports, and a plain box to leave them for. Apart from masked.fixture.tsx so both fit a
// phone-sized window, where a view below its edge is not found. Tests only; nothing imports it.
import { mount, signal, View } from "nsh";
import { MoneyInput, PercentInput, TextField } from "./fields";
import { Text } from "./text";

function App() {
  const digits = signal("12345");
  const round = signal("");
  const cut = signal("");
  const noMinus = signal("-500");
  const wholeNoMinus = signal("12345");
  const filed = signal("300000");
  const pct = signal("4");
  const other = signal("");
  return (
    <View class="gap-2 p-3">
      <View class="flex-row flex-wrap gap-x-3">
        <Text variant="cap">{`Digits: ${digits() || "empty"}`}</Text>
        <Text variant="cap">{`Round: ${round() || "empty"}`}</Text>
        <Text variant="cap">{`Cut: ${cut() || "empty"}`}</Text>
        <Text variant="cap">{`NoMinus: ${noMinus() || "empty"}`}</Text>
        <Text variant="cap">{`WholeNoMinus: ${wholeNoMinus() || "empty"}`}</Text>
        <Text variant="cap">{`Filed: ${filed() || "empty"}`}</Text>
        <Text variant="cap">{`Pct: ${pct() || "empty"}`}</Text>
      </View>
      <View class="flex-row flex-wrap gap-2">
        <TextField width={100} label="Other" value={other()} onChange={(v) => other.set(v)} testID="m-other" />
        <MoneyInput width={100} label="Digits" whole entry="digits" value={digits()} onChange={(v) => digits.set(v)} testID="m-digits" />
        <MoneyInput width={100} label="Round" whole entry="round" value={round()} onChange={(v) => round.set(v)} testID="m-round" />
        <MoneyInput width={100} label="Cut" whole entry="cut" negative value={cut()} onChange={(v) => cut.set(v)} testID="m-cut" />
        <MoneyInput width={100} label="NoMinus" noMinus value={noMinus()} onChange={(v) => noMinus.set(v)} testID="m-no-minus" />
        <MoneyInput width={100} label="WholeNoMinus" whole entry="digits" noMinus value={wholeNoMinus()} onChange={(v) => wholeNoMinus.set(v)} testID="m-whole-no-minus" />
        <MoneyInput width={120} label="Filed" whole reads="centavos" entry="digits" value={filed()} onChange={(v) => filed.set(v)} testID="m-filed" />
        <PercentInput width={100} label="Pct" whole value={pct()} onChange={(v) => pct.set(v)} testID="m-pct" />
      </View>
    </View>
  );
}

mount(App);
