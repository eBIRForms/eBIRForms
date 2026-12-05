# Fast TIN input on NSH 0.8.0

Result: **app bug, fixed app-side**. The app's `DigitCellInput` copied the pre-0.8 OTP caret rule. Upstream isolated the same defect in `hexuria/nsh` commit `4ec4ee2b629dc2e50a2b4cc8667b7f63d8690a43` (`base: Keep an OtpInput's caret where AppKit reports it ahead of the edit (#3785)`): AppKit reports the caret an edit leaves before the edit's text, so a caret at `n` is compared with the old text of length `n - 1` and pulled back; the next fast key is inserted before the last digit.

## Evidence

- Before: [`tin-burst-before.gif`](https://github.com/eBIRForms/eBIRForms/blob/proof-media/946/docs/proof/nsh-080/tin-burst-before.gif) — a real fast 12-digit keyboard burst `000123453000` left the nine-digit TIN as `001234530` in the pre-fix fixture run (the first probe also produced `530001200`).
- After: [`tin-burst-after.gif`](https://github.com/eBIRForms/eBIRForms/blob/proof-media/946/docs/proof/nsh-080/tin-burst-after.gif) — the same real fast burst left `000123453`.
- The app-side fix is the same upstream rule — a collapsed caret reported beyond the modelled end is ahead of its edit and is left alone; carets inside the model still return to the end. That caret-ahead guard came to `main` through #852; this pull request's `nsh/ui/fields.tsx` change is only the selection forwarding (`selectTextOnFocus`, `clearSelection`, `selectAll`).

## Driver reproduction and its limit

`agent-recipes/e2e/tin-burst.json` is the regression recipe: it plants `legacy-fixture-locked`, passes the mock gate, types the 12-digit burst into public target `auth-tin`, and asserts `000123453`. It runs with mock accounts only and never types a PIN.

The gpui-agent recipe is necessary regression coverage but is **not sufficient proof of the original macOS failure** today. Its semantic and virtual type paths both passed even with the pre-fix app code because the kit's macOS synthetic input sends events directly with `NSWindow.sendEvent` in `nsh-platform-macos/src/synth.rs`; that serializes each edit instead of reproducing the real keyboard event ordering/timing that exposed the AppKit selection-before-text race. The before/after proof above therefore uses real keyboard input while the driver-owned run is held at the same screen; the driver still owns launch, mock sign-in, target focus, assertions and artifacts.

## Upstream driver-fidelity issue text

Title: `macOS agent typing does not reproduce real keyboard input ordering`

```text
On macOS, the agent's type path cannot reproduce input races that real keyboard typing exposes. `nsh-platform-macos/src/synth.rs:type_text` loops characters and calls the window's `sendEvent` directly. That makes every key edit complete synchronously before the next key. Real keyboard input is posted through AppKit and can interleave selection and text reports differently; upstream issue #3780 / commit 4ec4ee2b629dc2e50a2b4cc8667b7f63d8690a43 documents one visible consequence: fast typing reorders digits when a component handles the selection report before the text report.

A minimal reproduction is an NSH input component whose `onSelectionChange` clamps the caret to the end of the last reported text. Type the same characters (a) through the agent's `type` and (b) through real macOS keyboard events at roughly keyboard-repeat speed. The real keyboard can produce caret-ahead-of-text reports; the agent's direct `sendEvent` path does not, so the defect is invisible to driver tests.

Please either post synthesized key events through the same AppKit event path real keyboards use (or provide an explicit driver mode that does), or document that macOS synthetic typing is serialized and cannot reproduce real keyboard timing/order races.
```
