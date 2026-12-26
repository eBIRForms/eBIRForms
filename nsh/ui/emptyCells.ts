// Test help: empties digit cells (a TIN, a PIN, a code) as a person does, digit by digit. The cells keep the caret at
// their end, so Select All selects nothing there.
import type { App } from "nsh/test";

export async function emptyCells(app: App, id: string): Promise<void> {
  await app.press(id);
  for (let left = (app.value(id) ?? "").length; left > 0; left--) await app.keyboard.press("backspace");
}
