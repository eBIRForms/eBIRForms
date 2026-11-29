# PR #674 Windows real-window targeted proof

App commit: `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4`; nsh `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; nsh tool `nsh 0.6.1 (c47f05e)`.

Scope: real Windows window (not headless), scratch database `C:\Users\Administrator\BuwizNsh\agents\674-targeted.db`, safety vars `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`. No file was chosen or imported. The scratch database, WAL/SHM, owner lock, and local token file were removed after the run.

## Targeted caret/paste and file-dialog results

| Check | Result | Evidence / note |
|---|---|---|
| Mid-string type: `abcdef` + two left + type `X` becomes `abcdXef` | PASS | `caret-paste-receipt-initial-modv-failure.json`, steps `type-mid-string` and `mid-string-proof`; `008-mid-string-proof.png` |
| Select-all then type replacement becomes `repl` | PASS | same receipt, steps `type-replaces-selection` and `selection-type-proof`; `011-selection-type-proof.png` |
| Paste replacement + caret-after-paste, ending at `abcdXYZ` | PASS at real OS-input level; RECIPE STEP FAILED at automation level | Windows clipboard was exactly `XY`. The recipe's `mod+v` step was refused by gpui-agent: `` `mod+v` pastes the system clipboard, which was not set by this run ``. Driving the real window with OS-level Ctrl+V pasted `XY` over the final selected `ef`; typing `Z` produced exactly `abcdXYZ`, verified by gpui assert (`manual-os-paste-assert.log`) and visible in `caret-paste-final.png` |
| File dialog open | PASS | `dialog-open-receipt.json` passed all steps; native Windows Open dialog visible in `file-dialog-open.png` |
| Dialog close/no hang | PASS | Escape closed the native dialog without choosing a file; `file-dialog-closed.png` |
| Post-close app responsiveness | PASS | `post-close-click-general.log`: click on `settings-nav-general` exited 0 and the tree changed to the General settings page; `post-general-snapshot-refs.log` |

## Harness / recipe deviations

- The original caret recipe is semantically right for a real user (`mod+v` should read the system clipboard), but the current gpui-agent Windows host cannot inject that action in this proof. It refused `mod+v` because the clipboard was not set by the same recipe run, even though the Windows clipboard had been set to exactly `XY` externally.
- I tested the suggested correction (`paste` op with text `XY`). The recipe validated, but the host rejected it as `unsupported_op` because `paste` is not in the window plane's feature list. That attempt is preserved in `caret-paste-*corrected-paste-unsupported*`; the caret recipe file was restored to its original `mod+v` form.
- `dialog-data-recipe.json` initially failed because `birth_date` was `01/15/1990`; the host requires `YYYY-MM-DD`. I corrected the proof recipe copy to `1990-01-15`, reran it, and all four data-plane steps passed. The initial failure logs are preserved as `dialog-data-*initial-date-failure*`.
- `gpui-agent shutdown` is unsupported for this attached app (`shutdown is unsupported for an attached app; stop the host process instead`), so I closed the window through the app's own close confirmation and chose Quit.

## Smoke suite evidence

The handoff said the real-window smoke run was already complete; I did not rerun it. I inspected and copied its evidence from `C:\Users\Administrator\BuwizNsh\evidence\e2e\windows-20261129-024746`. Its `app.log` confirms a real Windows host (`Windows (DEVINBOX) connected`) at app `e7b3b7ac`, nsh `c47f05ef`, tool `nsh 0.6.1 (c47f05e)`.

| Recipe | Result |
|---|---|
| setup-start | pass |
| sign-up | pass |
| tax-year | pass |
| navigate | pass |
| open-2551q | pass |
| money-boxes | pass |
| sheet-press | pass |
| delete-row | pass |
| queue | pass |
| birth-date | pass |
| sign-out | known gap: `locked-screen` not found; sign-out requires an admin PIN/TOTP and the suite safety rules forbid typing into a PIN box |

No BEFORE evidence folder was present in this checkout, so I could not independently diff a BEFORE report. Against the gaps named for this proof, the AFTER evidence closes the real-window caret/paste behavior and the native file-dialog open/close/no-hang behavior. The pre-existing sign-out known gap remains. I found no new product gap; the paste/mod+v issue is a gpui-agent automation capability gap, not an app behavior failure, because real OS Ctrl+V worked.
