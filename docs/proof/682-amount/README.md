driver: gpui-agent-cli 0.5.0

# Issue #682 proof: money boxes write once when left

Final implementation head prepared for the pull request: `cdc0e77dc729b6db3288bc91399fe4d33b54f545`, a merge of main `bb9e24bff5343b3534246905270c4314eef0aa72` into the implementation branch.
The platform videos were recorded before that required merge: the iPhone product head was `88e90cbe716a40dab2b671efdca42b0812fb7c6f` and the macOS product head was `6576f5622e1a9ce535a9f5c6e0adb3d391a9552e`. The later main commits integrated into the final head are the date write-once change, print/test additions, settings-log selection and test-fixture address cleanup; they do not change the amount flows these videos capture. The merged-head headless amount-leave, amount-note, row-drawer, field, focus, and date write-once tests all pass.

macOS proof head detail: every commit from `6576f5622e1a9ce535a9f5c6e0adb3d391a9552e` through iPhone head `88e90cbe716a40dab2b671efdca42b0812fb7c6f` changed only phone recipes or phone recipe metadata, so the macOS product code and desktop recipes under test are the same as at the clean iPhone head.

Toolchain and host facts:

- NSH pin: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- `gpui-agent-cli 0.5.0`
- `cargo 1.99.0 (5f94df478 2026-08-27)`; `RUSTC_WRAPPER` empty
- macOS arm64 desktop host
- iPhone 17 Simulator, iOS 26.5, UDID `EDD9B083-63F1-44E6-9A7B-0A6964CC2561`
- every run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1` and the runner's fresh scratch database; Queue, Send and Submit were not pressed

## Commands

The iPhone runs were:

```sh
python3 scripts/e2e ios amount --out <out> --record --reply-timeout-ms 20000
python3 scripts/e2e ios smoke --only setup-start --only sign-up --only tax-year --only open-2551q --only money-boxes --out <out> --record --reply-timeout-ms 20000
```

The macOS runs were the same suite selections with `macos` in place of `ios`; the runner does not record desktop video, so the full screen was recorded separately with ffmpeg's avfoundation screen device. Recipes are copied under `recipes/` exactly as run. The smoke runs stop after `money-boxes` by design: they prove the money recipe without exercising Queue.

## Results

| proof | app sha | result | key recipe time |
|---|---|---:|---:|
| macOS amount suite | `6576f562` | 5/5 pass | amount-leave 46,961 ms |
| macOS smoke money selection | `6576f562` | 5/5 pass | money-boxes 18,305 ms |
| iPhone amount suite | `88e90cbe` | 5/5 pass | amount-leave 34,643 ms |
| iPhone smoke money selection | `88e90cbe` | 5/5 pass | money-boxes 21,528 ms |

Each folder has the runner report (`report.md`, `report.json`, `run.log`, `app.log`), the relevant recipe receipt, the recipe's mp4 as `recording.mp4`, and the step screenshots under `screenshots/`.

## What the amount-leave videos show

1. **Slow typing:** `1234.56` typed at 400 ms per key in Item 15. Nothing is written per key; on leaving, the box shows `1,234.56` and Item 18's accessibility name is `Total Tax Credits/Payments: 1,234.56`.
2. **Fast typing:** `500.25` typed as a burst in Item 16; on leaving it is `500.25`.
3. **Click/tap at the end and refocus:** returning to Item 15 and typing `5` at the end leaves `1,234.57`.
4. **Check while focused:** Item 16 is cleared and `750` typed, then Check is pressed while the box still has the keys. The forced leave commits before validation and the box shows `750.00`.
5. **Refused over-long amount:** a 20-digit amount typed in Item 16 is refused on leave; the box keeps the return's prior `750.00` rather than storing the refused text.

The smoke money videos show the ordinary smoke money path on a fresh scratch database: Item 16 `500.25` and Item 15 `1234.56` typed with paced keys, Item 15 settling to `1,234.56` only when left, remaining settled on refocus, then zeroed for the rest of smoke and Amended No selected.

## Evidence map

- `macos-amount/recording.mp4` — full macOS screen for the amount suite
- `macos-smoke-money/recording.mp4` — full macOS screen for the smoke money recipe
- `ios-amount/recording.mp4` — iPhone Simulator amount-leave recipe, including the software keyboard and paced keys
- `ios-smoke-money/recording.mp4` — iPhone Simulator smoke money recipe
- `*/screenshots/` — the driver screenshots for the money-box steps named above
- `recipes/` — exact recipe files/metadata used for these runs

Known evidence limitation: the final phone recipes do not wait for a `system-keyboard` semantic node. The simulator's decimal pad is visible in the iPhone videos and the host reports the `software_keyboard` feature, but in this host build the semantic tree did not reliably expose the keyboard node, so the recipes drive physical presses and typed keys directly instead of asserting that node.

---

# Historical partial notes (kept from the first machine)


Branch `fix/682-amount-commit-on-leave` at ccbb49ea9, based on main 08e753f05 (pre-#632; #632 merged later, main is 608d51bfe+).

## What this folder is

The machine recording the screen videos died (0 GB disk, pinned macOS-update snapshots) before step 4 (real-app recordings) could start. **No videos exist.** This file preserves every measurement taken so they are not lost.

## Red lines measured at main 08e753f05 (step 2, tests first)

The five tests of the issue's "Done when" were written first and run at main:

- (1) slow typing 400 ms apart — **FAILS at main**: `expected "1,234.00" to be "0.00"` — mid-typing the return already holds the prefix amount 1,234.00, proving the per-key write the issue abolishes.
- (2) burst 500.25 — already passes at main (the burst lands inside one flush window).
- (3) click-at-end + type 5 + leave — passes at main; today's result pinned as **"1,234.57"** (the 5 lands as a third decimal digit and the leave's settle rounds), the documented official-program reading until board step 27 (#677).
- (4) Check/Queue while focused — passes at main trivially (per-key writes already flush); it becomes the real forced-leave test after the change.
- (5) refused 20-digit amount — already passes at main (the rollback machinery keeps it out even today); expects note prefix `Item 15: you typed 12,345,678,901,234,567,890.00; the return holds `.

## Implementation state on the fix branch (step 3, partial)

All five tests PASS on the branch. Verified during development with per-file runs:
`FormPageAmountCommitOnLeave.test.tsx` 5/5 green; updated `controls.test.tsx`, `FormPage.test.tsx`, `FormPageFixes.test.tsx`, `FormPageHeavy.test.tsx`, `penaltyMark.test.tsx`, `FormPageTinGate.test.tsx` green per-file.

The full gates were never run at the branch head — the disk filled first. Owed: `just nsh-check`, the whole `just nsh-test`, `cargo test --workspace --no-fail-fast`.

## Unfinished defect: the row drawer's Done gate (the one real bug left)

Proven by instrumented probe runs (temporary logging, since removed):

1. Focus tracking works: when Done is pressed with a money cell focused, `settleClose` sees `held= frm1600VT:txtPg1P2TaxBase1 kind= money` and forces the leave.
2. The write chain works: `edit probe: frm1600VT:txtPg1P2TaxBase1 "1000.00"` then `rejection probe: frm1600VT:txtPg1P2TaxBase1 "Choose this row's ATC first."` — the commit-on-leave write lands and the host refuses it, synchronously in the flush.
3. **But the close judge still closes**: `gate probe: openRow= 0 cur= 0 blocked= false r= null` is logged AFTER the rejection probe — meaning when `idle()` resolves, `s.rejected` already holds the rejection, yet `blocked()` reads `false`. The refusal signal (`sRefusal`, refreshed by `publishBoxes`) has not been republished at judge time, or `keys[cur]` indexing does not cover the key. The judge must either wait for the publish cycle or read `s.rejected` directly.
4. Control experiment: when an ATC pick is attempted first (itself refused: Item 10 unanswered), the drawer DOES stay open with refusal and unfinished showing — so the gate machinery can work once a publish cycle has run, confirming the ordering-gap theory.

Test harness facts needed for the rewrite: fixture `edits` keys must be FULL form keys (`"frm2551Qv2018:txt15"`); probe keys are full keys; raw filter `cd nsh && nsh test <file> --filter "x"` (the just recipe breaks on spaces/parens in filter args); `app.type`/`app.paste` act at END of text; `app.submit(BOX)` = Enter; `app.keyboard.press("tab")` works as leave on the main form page but did NOT produce the refusal in the row drawer.

## Next steps for a fresh machine

1. Clone, checkout `fix/682-amount-commit-on-leave` (ccbb49ea9), merge main (608d51bfe+) into it — merge, never rebase; pushed commits are never rewritten.
2. Fix the row-drawer gate ordering per section above; `rowDrawer.test.tsx` is the spec.
3. Run the owed gates; then step 4 (recordings) exactly as the issue job spec describes: recipes already exist at `agent-recipes/e2e/amount-leave.json`, `amount-leave-phone.json`, suite `amount.json` (validated, 0 problems).
4. Then step 5: PR "Closes #682".
