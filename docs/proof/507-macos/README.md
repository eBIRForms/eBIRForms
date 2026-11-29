# PR #507 macOS smoke proof

Final macOS proof at app commit `2443dcd11e54f834aa226bc8429341cf415e64d5`. The app was a debug development-host build with an isolated Cargo target directory. Every app run used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, and `BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` was unset. The runner used a fresh scratch database and removed it afterward. `--allow-send` enabled only the dry-run queue/send rehearsal; nothing was sent to the production relay, production account server, or real BIR.

## Gates

| gate | result | evidence |
|---|---|---|
| `just e2e check smoke` | pass | 12 recipes, 40 files validated by gpui-agent-cli 0.5.0, 0 problems |
| `just e2e macos smoke --allow-send` | pass with known gap | 10 pass, 0 fail, 1 known gap, 1 skipped |

The runner still exits 1 because the pre-existing `sign-out` known gap is counted as not green. This is the expected acceptable result.

## Red before

At the original head `be5e007d688bde7e0b89fa97abf93c0410579fc3`:

- `queue-send` failed at `s27a`: `fp-pill-count` still existed when it should be absent.
- `queue` failed at `s27a`: `fp-pill-count` still existed when it should be absent.

Intermediate diagnosis showed that the desktop send recipe did not save the business-start-date and annual-income-tax-election prerequisites. The final recipe answers those through the form's own prerequisite banners and saves them to the tax profile; the following queue recipe consumes the saved facts.

## Green after

| # | recipe | result | ms | note |
|---|---|---|---:|---|
| 1 | setup-start | pass | 745 | |
| 2 | sign-up | pass | 8579 | |
| 3 | tax-year | pass | 6546 | |
| 4 | navigate | pass | 8749 | |
| 5 | open-2551q | pass | 1648 | |
| 6 | money-boxes | pass | 18205 | |
| 7 | sheet-press | skipped | 0 | no desktop variant |
| 8 | delete-row | pass | 12991 | |
| 9 | queue-send | pass | 32023 | dry-run send rehearsal |
| 10 | queue | pass | 16612 | consumes the saved profile facts |
| 11 | birth-date | pass | 4589 | |
| 12 | sign-out | known gap | 11993 | issue #450: auth bypass leaves no lock screen after logout |

## Files

- `report.md` and `report.json`: the runner's final ordered suite report.
- Passing screenshots are under the numbered recipe folders.
- `12-sign-out/failure.png` shows the known sign-out bypass gap.

Text evidence was sanitized to remove concrete machine home paths and machine/account identifiers.
