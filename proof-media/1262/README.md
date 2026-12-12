driver: gpui-agent-cli 0.6.0

# PR #1262 iPhone sign-up proof

App/proof commit: `bd2e5a3652814b18a723f394710f144e4fe0141b` (`bd2e5a36`).
NSH: `nsh 0.8.1+hexuria.1 (901ad80)`; sibling `../nsh` commit `901ad805c25074359b7b6566e8bb9232aa72794f`, matching `nsh/kit-pins.toml`.
Simulator host unit: `nsh-app-nsh-app-ebirforms-d97e3e8f-ios-host-16aed90d45bbe8b3`; final on-disk executable SHA-256 `fb283f1597113fd7beda9400267977f4acc1a0e5284ddd40d2856d07c44dbf2a`.
Simulator: iPhone 17 Pro, iOS 26.5 (`PhoneSignUp-iPhone17Pro`, fresh scratch device). Accounts: loopback mock account server. `BIR_AUTH_BYPASS=0`; the other dry-run/test safety settings remained on. No production account server, relay, database, or BIR endpoint was used.

## Counted runs

| run | recording | sign-in-mock-fresh | setup-start | sign-up | result |
|---|---|---|---|---|---|
| `ios-20261212-114706` | no | pass, 11/11 steps | pass, 3/3 steps | pass, 33/33 steps | PASS |
| `ios-20261212-114924` | no | pass, 11/11 steps | pass, 3/3 steps | pass, 33/33 steps | PASS |
| `ios-20261212-115140` | yes | pass, 11/11 steps | pass, 3/3 steps | pass, 33/33 steps | PASS |

Total: three independent sign-up runs, 3/3 PASS. `runs/ios-20261212-115140/*/recording.mp4` is the recorded run; its three recordings are valid MP4s of about 10.4 s, 1.3 s and 24.9 s.

## Gates at the same recipe content

| command | result |
|---|---|
| `/opt/homebrew/bin/python3.13 -m unittest discover -s scripts/tests` | PASS, 1287 tests, 91 skipped |
| `just e2e check smoke` | PASS, 14 recipes / 51 files / 0 problems |
| `just e2e check store-shots` | PASS, 18 recipes / 31 files / 0 problems |
| `just e2e check store-shots-apple` | PASS, 13 recipes / 23 files / 0 problems |
| `just e2e check store-shots-ios` | PASS, 16 recipes / 16 files / 0 problems |
| `just e2e check store-trailer` | PASS, 14 recipes / 21 files / 0 problems |

Note: an earlier passing iteration (`ios-20261212-110920`) is deliberately not counted or included because Cargo had reused the stale A4-tree host unit `421eeef0f3b93368`. The three runs above used the correct main-tree unit `16aed90d45bbe8b3`. The sign-up step count is now 33 because review commit `bd2e5a36` replaced the two no-op timed waits and removed `keyboard-settle`.

## Files

Each run directory keeps the runner's `report.md`, `report.json`, `run.log`, `app.log`, `mock-account.log`, recipe receipts, screenshots, and slice receipts. The recorded run also keeps one `recording.mp4` per recipe.
