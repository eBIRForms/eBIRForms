# Android two-account proof for issue #655, stacked head — PASSING

Date: 2026-11-29. Driver: gpui-agent-cli 0.5.0 on Android emulator `emulator-5554` (x86_64); mock account only on loopback `127.0.0.1:3008` through `adb reverse`. Scratch per-run database; `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`; nothing reached the real BIR, the production relay or the production account server.

**Result: `e2e two-accounts on android: 6 pass`.**

## Provenance

- App commit the binary was built from: `525f9374694475dc2667a9419fdbe59a6bf1e7b4` (`try/655-android-stack`; the two commits after it are this evidence commit only)
- `nsh --version`: `nsh 0.6.1 (8c78cfd)`
- `../nsh` checkout commit: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- Android dev runtime `lib/x86_64/libnsh.so` sha256: `670528141018a9fa6752fb60f7c58b217b320978c219c1c47cc02fc2224d9b3b` (nsh-build `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`)
- Stack bases: #613 `e25e012082440b53f86954c9fdfbb6dc4f4c6d10`, #618 `48de7a0a0951fe96c85389fc71974219050c2de9`

## Per-case results (in order)

| Case | Result | Time |
|---|---|---|
| `a-sign-in` | pass | 30.2s |
| `a-home-profile-draft-out` | pass | 48.9s |
| `b-sign-in` | pass | 28.7s |
| `b-home-neither-own-out` | pass | 53.3s |
| `a-sign-in-again` | pass | 28.8s |
| `a-home-sees-own` | pass | 31.1s |

What this proves on a real Android emulator: two accounts sign in and out on one device through the real gate against the loopback mock; each creates its own taxpayer profile in its own room; A's palette search while signed in as B finds nothing of A's; after signing back in, A sees its own taxpayer again and none of B's. The per-run rooms-mode device marker was proved before the recipes (see `run.log`).

## Files

- `report.md` / `report.json` / `run.log`: runner report and event log, machine home paths replaced by `<home>`.
- Per-recipe folder `NN-name/`: `recording.mp4` Android screen recording of the whole recipe, `receipt.json` the gpui-agent receipt, `shot-*.png` step screenshots.

## Notes for reproduction

The suite's invented TINs pass the official check digit (`12345678800000` for A, `98765432100000` for B); an invented TIN that fails it adds a validation row to the sign-up form, which on Android pushes the create button under the system navigation strip — the failure mode documented in this branch's earlier evidence round.
