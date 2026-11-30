# Issue 746: iPhone queue date sheet

Proof at app commit `880066e3c`, with the repository-pinned NSH kit `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` (`nsh 0.6.1 (c47f05e)`), gpui-agent-cli 0.5.0, on the iPhone 17 Pro Simulator. The run used the required dry-run environment and a scratch database.

Command:

```sh
just e2e ios smoke --allow-send --only setup-start --only sign-up --only tax-year --only queue-send --only queue --out <out>
```

## Result

| recipe | result | ms |
|---|---:|---:|
| setup-start | pass | 587 |
| sign-up | pass | 22,675 |
| tax-year | pass | 7,726 |
| queue-send | pass | 36,315 |
| queue | pass | 32,116 |

The passing queue step log is [queue-receipt.json](queue-receipt.json); the Queue-visible screenshot is [queue-pass.png](queue-pass.png). The run summary is [report.md](report.md).

## Cause

This was a recipe bug, not an app-close bug. In the old phone flow, the form's Set link intentionally opened the business-start-date sheet by itself: `DateTouchField` has `autoOpen` for exactly that link (`nsh/ui/dateSheet.tsx`). The old recipe then pressed the row underneath the open sheet instead of typing in `tp-branch-business_start_date-sheet-input` and pressing `tp-branch-business_start_date-sheet-done`, so gpui-agent correctly reported the row as occluded by a calendar day in the sheet.

A person completes that sheet through its input and Done button. The existing headless coverage in `nsh/screens/form/FormPagePrerequisites.test.tsx` does exactly that and waits for the sheet input to be gone, so no app fix or new red-first app test was needed.

Current main's phone queue recipes no longer use that old profile-editor date-sheet path; they answer the inline prerequisite cards. Their remaining iPhone blocker was different: the recipes required `system.keyboard_hide`, which the iOS host does not list. The fix removes those unsupported hide steps and the matching `needs_feature` gates only on the shared phone path used by iOS. Android lists `system.keyboard_hide`, so separate Android variants keep the two hide steps through the runner's existing per-OS variant keys. The iOS phone recipes already scroll the next control into view, and the first press outside a text box ends the text edit as a person's tap does.

Red before the recipe change on the same base: `queue-send` and `queue` were reported as `needs a host listing system.keyboard_hide` and did not run. Green after it: both pass in the table above.
