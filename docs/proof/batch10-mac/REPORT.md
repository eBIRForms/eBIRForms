APP
Smallest app fix: set `keyboardShouldPersistTaps="handled"` on the Settings section `Scroll` at `nsh/screens/settings/Settings.tsx:136` (the inner `settings-scroll`), so a tap on the `Turn on` button is not consumed as the keyboard-dismiss tap. Do not implement here.

# iPhone owner-return-handoff probe at exact main `403de4378e4ecc757e6bae6d2018fb27d9cb1925`

## Verdict

**APP.** This is not a `set_value` recipe defect. On the exact requested main commit, both person-like typing and the recipe's `set_value` put four digits into the owner-PIN control, and both then fail to complete on the first tap of **Turn on**. In all seven scored runs the first tap left the owner-PIN row present, the four masked digits still visible, and the switch unchecked. A diagnostic second tap of the same button, without retyping the PIN, completed immediately in all seven runs: the row disappeared and the switch became checked.

Because the second tap succeeds without retyping, the correct owner PIN `1357` did reach the app's controlled state in both input modes. The first tap is the failing action.

Prominent clean screen recording: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/APP-defect-iphone-type-3.mp4`

## Environment

- Repo: `/Users/devin/repos/main403`, detached exactly at `403de4378e4ecc757e6bae6d2018fb27d9cb1925`; working tree clean after the probe.
- App build evidence in each `app.log`: app `403de437`, NSH `88cc9f24`, tool `nsh 0.6.1 (88cc9f2)`, cargo `1.99.0`.
- gpui-agent CLI: `/Users/devin/BuwizNsh/tools-queue876873-agent/bin/gpui-agent`, version `0.5.0`.
- iPhone: exactly one booted during iPhone runs, iPhone 17 Pro UDID `405F45A9-B471-47B7-A5D9-E545EA624713`, iOS 26.5.
- iPad: created `main403-probe-iPad-mini`, iPad mini (6th generation), UDID `C876D0FE-621C-4886-896A-86FB534D04B6`, iOS 26.5; it was shut down after the run.
- Accounts: loopback mock accounts only; runner/mock mode used `BIR_AUTH_BYPASS=0` behavior; no sends, no real accounts, no `--allow-send`.
- Safety environment for app launches: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`; no live-send variables.
- Isolated target: `/Users/devin/BuwizNsh/target-main403`.

## Required 3+3+1 matrix

“First tap result” is the scored required behavior: enter PIN once, tap **Turn on** once. “Diagnostic second tap” was captured only after the scored final state, to distinguish wrong input/handler state from a missed first tap.

| Device / runtime | Input method | Run | Semantic value after input | First tap result | Diagnostic second tap | Key artifacts |
|---|---:|---:|---|---|---|---|
| iPhone 17 Pro, iOS 26.5 | person-like `type` | 1 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-1/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-1/probe/05-final.png`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-1/probe/05-final.json` |
| iPhone 17 Pro, iOS 26.5 | person-like `type` | 2 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-2/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-2/probe/05-final.png`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-2/probe/05-final.json` |
| iPhone 17 Pro, iOS 26.5 | person-like `type` | 3 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | recording `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-3/05-probe/recording.mp4`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-3/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-3/probe/05-final.png` |
| iPhone 17 Pro, iOS 26.5 | `set_value` exactly like recipe | 1 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | recording `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-1/05-probe/recording.mp4`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-1/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-1/probe/05-final.png` |
| iPhone 17 Pro, iOS 26.5 | `set_value` exactly like recipe | 2 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | recording `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-2/05-probe/recording.mp4`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-2/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-2/probe/05-final.png` |
| iPhone 17 Pro, iOS 26.5 | `set_value` exactly like recipe | 3 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | recording `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-3/05-probe/recording.mp4`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-3/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-3/probe/05-final.png` |
| iPad mini (6th generation), iOS 26.5 | person-like `type` | 1 | `••••` | **FAIL**: row remained; switch unchecked | **PASS**: row gone; switch checked | `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/ipad-type-1/probe/probe-result.json`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/ipad-type-1/probe/05-final.png`; `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/ipad-type-1/probe/05-final.json` |

Machine-readable summary: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/matrix-probe-results.json`

## Input-state findings

### Person-like typing

- `type` was delivered successfully in all three iPhone runs and the iPad run.
- The semantic tree reports the masked input value as `••••`; it does not expose literal `1357` because the input is masked.
- The visible cells also show four dots.
- The first tap of **Turn on** did not invoke the observable handler path: the row remained, the value remained `••••`, and the switch remained unchecked for the full 10-second scored wait.
- The diagnostic second tap, with no retyping, invoked the handler and completed. This proves the typed PIN was correct and `security.ownerPin` had the needed value.

### `set_value`

- `set_value` was delivered successfully in all three iPhone runs.
- As with `type`, the semantic tree reports `••••`, not literal `1357`, because the control is masked.
- The first tap failed exactly as it did after person-like typing.
- The diagnostic second tap succeeded without retyping. Therefore `set_value` did update the app state sufficiently for `verify_owner_pin` to pass; the batch failure is not caused by `set_value` writing a wrong or empty PIN.

## Exact file/line conclusion

The behavioral difference is not `type` versus `set_value`; both input paths behave the same. The first tap is consumed by the platform's keyboard-dismiss behavior because the Settings section scroll view does not opt out of the default `keyboardShouldPersistTaps="never"` behavior.

Relevant exact locations:

1. `nsh/screens/settings/Settings.tsx:136-139` — the inner Settings section scroll view:
   ```tsx
   <Scroll
     testID="settings-scroll"
     class="min-h-0 flex-1"
     contentClass={...}
   >
   ```
   It does not pass `keyboardShouldPersistTaps`.

2. `/Users/devin/repos/nsh/crates/nsh-core/src/ops.rs:1885-1888` — the default is `KeyboardTaps::Never`; the comment states that with `"never"` the tap only dismisses the keyboard.

3. `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/target.rs:907-918` — for `KeyboardTaps::Never`, a tap outside an input dismisses the keyboard.

4. `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/target.rs:921-926` — `tap_only` is true for a `KeyboardTaps::Never` scroll view outside the input.

5. `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/press.rs:42-44`, `99`, and `304-315` — the press recognizer marks such a touch as tap-only, and `release()` returns false for it, so the release is not reported as a press.

6. `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/target.rs:165-168` and `508-524` — the scroll-view keyboard tap recognizer dismisses the keyboard and cancels touches in the views under it.

7. `nsh/screens/settings/securityState.ts:124-135` — if `turnClientHandoffWithOwnerPin()` were invoked, it would immediately clear `ownerPin` at line 127 before validation. After the first tap the masked value remained `••••` for ten seconds, so there is no evidence that the handler ran. After the second tap the row disappeared and the switch became checked, proving the handler then ran and verification passed.

8. `nsh/screens/settings/Security.tsx:42-46` — the owner row wires `PinCells` to `security.ownerPin` and the button directly to `turnClientHandoffWithOwnerPin()`.

9. `nsh/ui/fields.tsx:1240-1250` — `DigitCellInput` calls `props.onChange(next)` as digits are edited, and `nsh/ui/fields.tsx:1257-1275` renders the visible cells from the controlled `props.value`. `PinCells` delegates to this input at `nsh/ui/fields.tsx:1339-1385`.

10. gpui-agent semantics inspected:
    - `/Users/devin/repos/nsh-gpui-agent/crates/nsh-agent-actions/src/lib.rs:1373-1395`: `type` focuses the input when needed and types text.
    - `/Users/devin/repos/nsh-gpui-agent/crates/nsh-agent-actions/src/lib.rs:1558-1580`: `set_value` focuses the input when needed, sends Select All + Backspace, then types the replacement text. It is not a direct native assignment.
    - `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/agent.rs:436-465` and `/Users/devin/repos/nsh/crates/nsh-platform-ios/src/synth.rs:304-331`: iOS input is inserted through the software keyboard/first responder as person-like text input.

## Smallest fix to implement later (not implemented)

In `nsh/screens/settings/Settings.tsx`, add:

```tsx
keyboardShouldPersistTaps="handled"
```

to the inner `Scroll` with `testID="settings-scroll"` at lines 136-139. This matches the existing pattern already used in `nsh/shell/Shell.tsx:117-120`, `nsh/screens/auth/parts.tsx:118`, and other app scroll surfaces. With `"handled"`, a tap on a real handler such as the **Turn on** button is not treated as merely a keyboard-dismiss tap.

A recipe-only double tap would probably work around the failure, but that is not the correct verdict or smallest product fix: the first real user tap is swallowed by app/platform behavior even after person-like typing.

## Raw evidence map

- Harness used for direct gpui-agent probes: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/probe_harness.py`
- Suite-shaped setup files copied/generated outside the repo: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/suite-files/`
- iPhone type runs: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-{1,2,3}/`
- iPhone set_value runs: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-{1,2,3}/`
- iPad type run: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/ipad-type-1/`
- Prominent recording copy: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/APP-defect-iphone-type-3.mp4`
- Type run 3 frame captures showing keyboard involvement: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-3/frames/`
- set_value run 1 frame captures: `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-setvalue-1/frames/`

Each run directory contains `run-meta.json`, `run.log`, `app.log`, `mock-account.log`, setup receipts, and `probe/probe-result.json` plus before/after semantic trees and screenshots.

## Notes and blockers

- No environmental blocker affected the verdict.
- The very first exploratory recipe-based probe failed before **Turn on** because its diagnostic assertion compared a secret against the masked semantic value (`expected` redacted, got `••••`). That exploratory run is preserved under `/Users/devin/BuwizNsh/evidence/main403-handoff-probe/iphone-type-1/report.md` and `05-probe-type/`; it is **not** counted in the 3+3+1 matrix. The direct harness matrix above is the valid evidence.
- iPhone type runs 1 and 2 do not have probe videos because the first harness version created the recorder before ensuring its output directory existed. Type run 3 and all three set_value runs do have videos. This does not affect their tree/screenshot/receipt evidence, and the prominent clean required recording is present.
- No repository source files were edited; nothing was committed or pushed.
