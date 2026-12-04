# batch12 macOS/iPhone gpui-agent proof summary

Date: 2026-12-04. Worktree: `$HOME/repos/ebirforms-batch12`. Evidence root: `$HOME/proofs/batch12-mac`.

## Scope and safety

- App build: one build from main `403de4378e4ecc757e6bae6d2018fb27d9cb1925` with `just nsh-build`; log `$HOME/proofs/batch12-mac/main-nsh-build.log` (`nsh-app-ebirforms` built in 49.8s, 6 warnings; TSX bundle built). The build output in `nsh/.nsh/out` is timestamped 05:18 and was not rebuilt during the matrix.
- Recipe/script heads: PR #1122 `eab4fd8f3359acd063fcf4a78cfc0240d652b547`; PR #1077 `c80cebbc60cf286388b7274e2959af2fd0f9bc7d`.
- Parent environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`; `BIR_AUTH_BYPASS` unset. In mock mode the runner refuses `BIR_AUTH_BYPASS=1` and launches the app with `BIR_AUTH_BYPASS=0`.
- Every run used loopback mock accounts at `127.0.0.1:3008`. The 12 PR1077 reports all used loopback mock relays `http://127.0.0.1:<port>` with `--no-forward`. No production account server, relay, SFTP, or BIR endpoint was used.
- Runs were sequential because the mock account server is fixed at port 3008.

## Runtime matrix

| PR | suite | target | suite passes | per-run recipe result | required relay evidence | classification |
|---|---|---|---:|---|---|---|
| #1122 | client-handoff | macos | **3/3** | 10/10, 10/10, 10/10 | n/a | pass |
| #1122 | client-handoff | ios | **0/3** | each 2/10 then same failure | n/a | deterministic recipe coverage/harness failure, not product |
| #1122 | owner-return-handoff | macos | **3/3** | 9/9, 9/9, 9/9 | n/a | pass |
| #1122 | owner-return-handoff | ios | **3/3** | 9/9, 9/9, 9/9 | n/a | pass |
| #1077 | 527-server-ended-gate | macos | **3/3** | 13/13, 13/13, 13/13 | relay counts `[0,0,0]`; `nothing-sent-after-end=pass` in all 3 | pass |
| #1077 | 527-server-ended-gate | ios | **3/3** | 13/13, 13/13, 13/13 | relay counts `[0,0,0]`; `nothing-sent-after-end=pass` in all 3 | pass |
| #1077 | 527-server-ended-positive | macos | **3/3** | 9/9, 9/9, 9/9 | relay counts `[1,1,1]`; `positive-send-arrives=pass` in all 3 | pass |
| #1077 | 527-server-ended-positive | ios | **3/3** | 9/9, 9/9, 9/9 | relay counts `[1,1,1]`; `positive-send-arrives=pass` in all 3 | pass |

Total: 21/24 suite repetitions passed. The only failing group was `client-handoff` on iOS.

## The one runtime failure

`client-handoff` iOS failed identically in run1, run2, and run3:

- `sign-up` was skipped with note `no phone variant`.
- Then `client-second-profile` failed at step `seed-owner-pin`.
- Exact error: `profile.save requires args.name when the taxpayer does not exist`.
- Error code: `host_error`.
- Failure screenshot: none; exact report text is `screenshot_unavailable: this host has no pixel surface` because this is a data-plane host error before a UI target action. The failure tree contains only the root window named `eBIRForms`.
- First failure evidence: `$HOME/proofs/batch12-mac/pr1122/client-handoff/ios/run1/report.json` and `$HOME/proofs/batch12-mac/pr1122/client-handoff/ios/run1/04-client-second-profile/failure-tree.json`.

Classification: **not a product failure**. It is a deterministic suite coverage/harness gap inherited from main. Main `403de437` and PR #1122 both define `sign-up` in `client-handoff.json` with desktop platform variants only (`linux`, `macos`; PR #1122 adds `windows`) and no `ios`, `phone`, or fallback `file`. Therefore iOS skips owner sign-up and the next data-plane seed has no taxpayer. No isolation run against an owning PR was needed because this is not a failure introduced by either PR; the same structural condition exists in main.

## Static `just e2e check` comparison

Plain checks use the exact requested command shape `just e2e check <suite>`:

| suite | main problems | head problems | delta | notes |
|---|---:|---:|---:|---|
| client-handoff (#1122) | 3 | 4 | +1 | all are PIN-fixture typing warnings; the +1 is the new `windows-owner-return.json` PIN fixture |
| owner-return-handoff (#1122) | 5 | 6 | +1 | all are PIN-fixture typing warnings; the +1 is the new `windows-owner-return.json` PIN fixture |
| 527-server-ended-gate (#1077) | 0 | 0 | 0 | clean |
| 527-server-ended-positive (#1077) | 0 | 0 | 0 | clean |

With the actual mock mode used by the runs, `just e2e check client-handoff --accounts mock` and `just e2e check owner-return-handoff --accounts mock` both report **0 problems** on #1122. Main also reports 0 problems for the mock-mode checks. Thus the plain-check delta is a static PIN-fixture checker artifact of adding Windows variants, not a runtime/product failure.

Logs:
- Main: `$HOME/proofs/batch12-mac/main-checks/`
- PR heads: `$HOME/proofs/batch12-mac/checks/`

## Unit tests

The first attempt used the machine default `/usr/bin/python3`, which is Python 3.9.6. That was an infrastructure mistake and failed with 6 interpreter-version errors (`list[str] | None`, `datetime.UTC`, `zip(strict=True)`); logs are `unit/pr1122-unittest.log` and `unit/pr1077-unittest.log`.

The exact command was then rerun with a `python3` shim resolving to Homebrew Python 3.12.15:

```sh
python3 -m unittest discover -s scripts/tests
```

Results:

| head | Python | result |
|---|---|---|
| #1122 `eab4fd8f` | 3.12.15 | **OK**, 1141 tests, 88 skipped, 0 failures/errors |
| #1077 `c80cebbc` | 3.12.15 | **OK**, 1147 tests, 88 skipped, 0 failures/errors |

Logs:
- `$HOME/proofs/batch12-mac/unit/pr1122-unittest-py312.log`
- `$HOME/proofs/batch12-mac/unit/pr1077-unittest-py312.log`

## Exact command shapes

For run numbers 1, 2, and 3:

```sh
just e2e macos client-handoff --accounts mock --out $HOME/proofs/batch12-mac/pr1122/client-handoff/macos/runN
just e2e ios client-handoff --accounts mock --out $HOME/proofs/batch12-mac/pr1122/client-handoff/ios/runN
just e2e macos owner-return-handoff --accounts mock --out $HOME/proofs/batch12-mac/pr1122/owner-return-handoff/macos/runN
just e2e ios owner-return-handoff --accounts mock --out $HOME/proofs/batch12-mac/pr1122/owner-return-handoff/ios/runN

just e2e macos 527-server-ended-gate --accounts mock --allow-send --out $HOME/proofs/batch12-mac/pr1077/527-server-ended-gate/macos/runN
just e2e ios 527-server-ended-gate --accounts mock --allow-send --out $HOME/proofs/batch12-mac/pr1077/527-server-ended-gate/ios/runN
just e2e macos 527-server-ended-positive --accounts mock --allow-send --out $HOME/proofs/batch12-mac/pr1077/527-server-ended-positive/macos/runN
just e2e ios 527-server-ended-positive --accounts mock --allow-send --out $HOME/proofs/batch12-mac/pr1077/527-server-ended-positive/ios/runN
```

Check and unit commands:

```sh
just e2e check client-handoff
just e2e check owner-return-handoff
just e2e check 527-server-ended-gate
just e2e check 527-server-ended-positive
python3 -m unittest discover -s scripts/tests
```

## Evidence layout

Every `runN` directory contains `report.md`, `report.json`, `run.log`, `app.log`, mock account/relay logs where applicable, recipe receipts, screenshots, and failure trees where applicable.

- `$HOME/proofs/batch12-mac/pr1122/client-handoff/{macos,ios}/run{1,2,3}`
- `$HOME/proofs/batch12-mac/pr1122/owner-return-handoff/{macos,ios}/run{1,2,3}`
- `$HOME/proofs/batch12-mac/pr1077/527-server-ended-gate/{macos,ios}/run{1,2,3}`
- `$HOME/proofs/batch12-mac/pr1077/527-server-ended-positive/{macos,ios}/run{1,2,3}`
- Aggregate table: `$HOME/proofs/batch12-mac/aggregate.txt`
- Batch log: `$HOME/proofs/batch12-mac/logs/batch.log`
- Batch driver: `$HOME/proofs/batch12-mac/run-batch.sh`
- Correct-Python unit driver: `$HOME/proofs/batch12-mac/run-units.sh`

Useful key screenshots:
- Successful iPhone owner return showing both taxpayers: `$HOME/proofs/batch12-mac/pr1122/owner-return-handoff/ios/run1/09-owner-return-first-pin/010-s10.png`
- iPhone 527 gate after server-side end (`Continue with email`): `$HOME/proofs/batch12-mac/pr1077/527-server-ended-gate/ios/run1/12-gate-over-jobs/001-s1.png`
- macOS 527 gate after server-side end: `$HOME/proofs/batch12-mac/pr1077/527-server-ended-gate/macos/run1/12-gate-over-jobs/001-s1.png`
- Example positive mock-relay receipt (`status=accepted`, `forwarded=none`, `mock=true`): `$HOME/proofs/batch12-mac/pr1077/527-server-ended-positive/macos/run1/mock-relay/receipts/relay-afd6c2cccd7656e4.json`

## Infrastructure caveats

- `report.json` key `app_commit` is the current recipe-checkout head (`eab4fd8f` or `c80cebbc`), not proof that the app binary was rebuilt at that head. The binary/bundle were built once before the matrix from main `403de437`, as requested.
- The first `mock-account`/agent compile made the first macOS runs slower; later runs were warm. This did not affect outcomes.
- `just nsh-build` succeeded but reported 6 build warnings (`-v` needed to enumerate them). Neither PR touches Rust.
- The machine's default `python3` is Python 3.9.6 and cannot run the current script tests; a modern Python is required.
