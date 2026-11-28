# Issue #682 proof notes (partial — machine rebuilt before completion)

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
