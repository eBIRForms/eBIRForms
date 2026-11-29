# PR #674 Windows AFTER proof

Real-window Windows proof of `hexuria/buwiz-forms` PR #674 at verified head `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4`.

## Build under test

- App commit: `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4` (`e7b3b7ac`), branch content from `kit/pin-buwiz-next`.
- NSH checkout: `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` (`c47f05ef`), the checkout's `NSH_PINNED_REF`.
- nsh tool: `nsh 0.6.1 (c47f05e)`.
- gpui-agent: `gpui-agent-cli 0.5.0`.
- Dedicated Windows target folder: `C:\Users\Administrator\BuwizNsh\target-proof-e7b3b7ac` (empty before this build; no other checkout/commit used it).
- Provenance line from the real run: `build: app e7b3b7ac, nsh c47f05ef beside it, tool nsh 0.6.1 (c47f05e), cargo 1.99.0 ..., folder C:\Users\Administrator\BuwizNsh\target-proof-e7b3b7ac` (`smoke/app.log`).
- Host: real Windows desktop window (`os: windows`, `form_factor: desktop`, `database: test`), not headless.

Every app run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`, a scratch database, and demo/invented taxpayer values. `BIR_SFTP_LIVE` was not set. Nothing was sent to the production relay, account server, or BIR. The smoke scratch database and the targeted scratch database/WAL/SHM were removed after their runs.

## Smoke comparison: BEFORE vs AFTER

BEFORE on Windows at the old pin, as supplied for this proof: **10 pass + 1 gap**.

AFTER on Windows at `e7b3b7ac` / kit `c47f05ef`: **10 pass + 1 known gap**.

The one BEFORE gap did **not** close: `sign-out` is still the known suite-design gap because sign-out requires an admin PIN/TOTP and the suite safety rules forbid typing into a PIN box. No new product gap appeared. The runner exits 1 for this known gap, so the command's exit code is 1 even though the comparison is unchanged.

| # | Recipe | AFTER result | BEFORE result |
|---:|---|---|---|
| 1 | setup-start | pass | pass |
| 2 | sign-up | pass | pass |
| 3 | tax-year | pass | pass |
| 4 | navigate | pass | pass |
| 5 | open-2551q | pass | pass |
| 6 | money-boxes | pass | pass |
| 7 | sheet-press | pass | pass |
| 8 | delete-row | pass | pass |
| 9 | queue | pass | pass |
| 10 | birth-date | pass | pass |
| 11 | sign-out | known gap at `wait_until locked-screen` | gap |

Smoke evidence:

- Summary: `smoke/report.md`, `smoke/report.json`, `smoke/run.log`, `smoke/app.log`
- Command output: `smoke-command.log`
- Suite validation: `smoke-validation.log` (11 recipes, 30 files, 0 problems)
- Per-recipe receipts and screenshots: `smoke/01-setup-start/` through `smoke/11-sign-out/`
- The only failing/gap artifact: `smoke/11-sign-out/failure.png` and `smoke/11-sign-out/failure-tree.json`

## Targeted caret, selection, paste, and file-dialog exercise

Evidence is in `targeted/`; the video is `targeted/caret-paste-dialog-recording.mp4`.

| Check | Result | Evidence |
|---|---|---|
| Type into a real text field mid-string | PASS | `abcdef`, two left arrows, then `X` became exactly `abcdXef`; receipt steps `type-mid-string` and `mid-string-proof`, screenshot `targeted/008-mid-string-proof.png` |
| Select then type replaces the selection | PASS | Select-all then typing became exactly `repl`; receipt steps `type-replaces-selection` and `selection-type-proof`, screenshot `targeted/011-selection-type-proof.png` |
| Ctrl+V paste replaces the selection | PASS at real OS-input level | Windows clipboard exactly `XY`; real OS Ctrl+V replaced selected final `ef` |
| Caret lands after pasted text | PASS at real OS-input level | Typing `Z` after the paste produced exactly `abcdXYZ`; verified by gpui assert in `targeted/manual-os-paste-assert.log` and visible in `targeted/caret-paste-final.png` |
| Open-file dialog opens | PASS | Native Windows Open dialog visible in `targeted/file-dialog-open.png`; `targeted/dialog-open-receipt.json` passed |
| Open-file dialog closes without hanging | PASS | Escape closed it without choosing/importing a file; `targeted/file-dialog-closed.png` |
| App responsive after dialog close | PASS | `settings-nav-general` click succeeded and the semantic tree showed General; `targeted/post-close-click-general.log` |

Important automation caveat, not an app failure: the written gpui recipe's `mod+v` step was refused because gpui-agent requires clipboard text set by the same recipe run (`` `mod+v` pastes the system clipboard, which was not set by this run ``). The alternate `paste` recipe op validated but this Windows host does not list `paste` as a supported op. Both automation attempts and receipts are preserved. The actual user path requested for this proof — real OS-level Ctrl+V in the visible window — worked and produced the exact expected value.

Full targeted details: `targeted/targeted-report.md`.

Key screenshots:

- `targeted/caret-paste-final.png` — final field value `abcdXYZ`
- `targeted/file-dialog-open.png` — native open-file dialog over the real app
- `targeted/file-dialog-closed.png` — dialog gone, app back in Import / Export
- `smoke/11-sign-out/failure.png` — unchanged sign-out gap

## Proof recipes

- `caret-paste-recipe.json` — original proof recipe using `mod+v`; validation passed, but see the automation caveat above.
- `dialog-data-recipe.json` — data-plane setup for the demo taxpayer. Its proof copy uses ISO `birth_date` `1990-01-15`; the first attempt with `01/15/1990` was rejected by the host and is preserved in `targeted/dialog-data-*initial-date-failure*`.
- `dialog-open-recipe.json` — opens Settings > Import / Export and presses Import.

No application code was edited; this branch adds only this proof directory.
