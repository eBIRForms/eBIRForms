// The entry the PinCells tests open (pincells.test.tsx): a sign-in code of six cells, a masked PIN of four and a disabled one,
// each with a readout of what it reports. Tests only; nothing imports it.
import { mount, signal, View } from "nsh";
import "../theme/fonts";
import { PinCells } from "./fields";
import { AppButton } from "./buttons";
import { Text } from "./text";

function App() {
  const code = signal("");
  const pin = signal("");
  const autoPin = signal("");
  const autoCode = signal("");
  const off = signal("");
  const done = signal("none");
  const doneCount = signal(0);
  const focused = signal("none");
  return (
    <View class="gap-3 p-4">
      <Text testID="r-code">{`Code: ${code() || "empty"}`}</Text>
      <Text testID="r-pin">{`Pin: ${pin() || "empty"}`}</Text>
      <Text testID="r-auto-pin">{`AutoPin: ${autoPin() || "empty"}`}</Text>
      <Text testID="r-auto-code">{`AutoCode: ${autoCode() || "empty"}`}</Text>
      <Text testID="r-off">{`Off: ${off() || "empty"}`}</Text>
      <Text testID="r-done">{`Done: ${done()}`}</Text>
      <Text testID="r-done-count">{`DoneCount: ${doneCount()}`}</Text>
      <Text testID="r-focus">{`Focus: ${focused()}`}</Text>
      <PinCells
        testID="p"
        label="Sign-in code"
        length={6}
        value={code()}
        onChange={(v) => code.set(v)}
        onComplete={(v) => {
          done.set(v);
          doneCount.set(doneCount() + 1);
        }}
        onFocus={() => focused.set("code")}
      />
      <PinCells testID="p-mask" label="PIN" masked length={4} value={pin()} onChange={(v) => pin.set(v)} />
      <PinCells
        testID="p-auto"
        label="PIN"
        masked
        length={4}
        value={autoPin()}
        onChange={(v) => autoPin.set(v)}
        onComplete={(v) => {
          done.set(v);
          doneCount.set(doneCount() + 1);
          if (v === "1234") autoPin.set("");
        }}
      />
      <PinCells
        testID="p-auto-code"
        label="Sign-in code"
        length={6}
        value={autoCode()}
        onChange={(v) => autoCode.set(v)}
        onComplete={(v) => {
          done.set(v);
          doneCount.set(doneCount() + 1);
          if (v === "123456") autoCode.set("");
        }}
      />
      <PinCells testID="p-off" label="PIN" length={4} disabled value={off()} onChange={(v) => off.set(v)} onFocus={() => focused.set("off")} />
      <AppButton testID="clear-code" label="Clear code" onPress={() => code.set("")} />
      <AppButton testID="clear-pin" label="Clear PIN" onPress={() => pin.set("")} />
    </View>
  );
}

mount(App);
