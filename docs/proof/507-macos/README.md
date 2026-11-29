# PR #507 macOS smoke proof

Run on a real macOS machine at app commit `be5e007d688bde7e0b89fa97abf93c0410579fc3` (PR #507 head `be5e007d`). The app was a debug development-host build in an isolated Cargo target directory for this checkout. Every app run used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, and `BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` was unset. The runner used a fresh scratch database and removed it afterward.

## Gates

| gate | result | evidence |
|---|---|---|
| `just e2e check smoke` | pass | 12 recipes, 40 files validated by gpui-agent-cli 0.5.0, 0 problems |
| `just e2e macos smoke --allow-send` | fail | 8 pass, 2 fail, 1 known gap, 1 skipped |

`--allow-send` only enabled the suite's queue/send coverage inside the dry-run test environment. Nothing was sent to the production relay, production account server, or real BIR.

## Ordered smoke suite

| # | recipe | result | ms | note |
|---|---|---|---:|---|
| 1 | setup-start | pass | 1033 | |
| 2 | sign-up | pass | 8921 | |
| 3 | tax-year | pass | 6556 | |
| 4 | navigate | pass | 9203 | |
| 5 | open-2551q | pass | 1901 | |
| 6 | money-boxes | pass | 18022 | |
| 7 | sheet-press | skipped | 0 | no desktop variant |
| 8 | delete-row | pass | 13138 | |
| 9 | queue-send | fail | 22322 | `s27a`: `fp-pill-count` still existed when it should be absent |
| 10 | queue | fail | 16357 | `s27a`: `fp-pill-count` still existed when it should be absent |
| 11 | birth-date | pass | 4644 | |
| 12 | sign-out | known gap | 12332 | issue #450: auth bypass leaves no lock screen after logout |

## Failure shape

Both queue failures end at `s27a` with the validation-count pill still present. The failure screenshots show the two prerequisite banners still open: business start date and annual income-tax election. The macOS runs select `queue-send-desktop.json` and `queue-desktop.json`; unlike `queue-send-linux.json`, those desktop variants do not contain the steps that fill and save those two prerequisites (`eoptb`, `eoptf`, `eopte`, and `eopts` in the Linux variant). This evidence therefore points first to incomplete desktop recipe coverage rather than proving a macOS app regression.

## Files

- `report.md` and `report.json`: the runner's ordered suite report.
- Passing screenshots are under `01-setup-start/`, `03-tax-year/`, `04-navigate/`, `05-open-2551q/`, `06-money-boxes/`, and `11-birth-date/`.
- `09-queue-send/failure.png` and `10-queue/failure.png` show the failing queue state.
- `12-sign-out/failure.png` shows the known sign-out bypass gap.

Text evidence was sanitized to remove concrete machine home paths and machine/account identifiers.
