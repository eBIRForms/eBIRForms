# Android two-account proof for issue #655, stacked head — second round

Date: 2026-11-29. Driver: gpui-agent-cli 0.5.0 on Android emulator `emulator-5554`; mock account only on loopback `127.0.0.1:3008` through `adb reverse`. This is the re-run after fixing the sign-in recipe's OTP targeting; it is **partial evidence**: three of six recipes pass, the fourth fails at a layout wall described below.

## Stack

- #613 base `feat/relay-filing-rooms-a3a`: `e25e012082440b53f86954c9fdfbb6dc4f4c6d10`
- #618 merged base `e2e/accounts-mock`: `48de7a0a0951fe96c85389fc71974219050c2de9`
- #655 stack head at this evidence round: `c418ca1ff` (recipe fixes on top of `402a61c4`)
- NSH pin `8c78cfd` (CLI and both Android runtimes), target folder `<home>/BuwizNsh/target-nsh-655`

## Per-case result

| Case | Result |
|---|---|
| `a-sign-in` | **pass** (31.9s) — the OTP digits land in the `Sign-in code, 6 digits` textbox; the first-round defect is fixed |
| `a-home-profile-draft-out` | **pass** (55.0s) — profile creation, `2551Q` draft open, sign-out |
| `b-sign-in` | **pass** (31.3s) — second account signs in on the same device |
| `b-home-neither-own-out` | **FAIL** at s14 `wait_until tab-home`: the create-taxpayer press never reaches the app |
| `a-sign-in-again` | not run because `b-home-neither-own-out` is required |
| `a-home-sees-own` | not run because `b-home-neither-own-out` is required |

## The blocking defect, precisely

In the **second** first-run taxpayer setup of one app process (A signed in, signed out, B signed in), the new-taxpayer form lays out edge-to-edge behind the Android system navigation bar: the **Create taxpayer** button's center sits inside the navigation bar's strip, so the agent's press is swallowed by the system UI before it reaches the app. Explicit `scroll` ops on `auth-scroll` (both directions) do not move the view, and focus anchors on the low boxes do not shift it either — the failure screenshot and the video frame at the press moment are byte-identical in layout across six iterations, while A's first-run setup in the very same runs consistently lays out higher and passes. The form contents are correct (name, address, TIN root all landed; see `04-b-home-neither-own-out/failure.png`).

This is not the proof recipe's defect anymore — the recipe targets the right node and the press is delivered to exactly the coordinates the semantic tree reports; it is Android layout/inset behavior in the sign-out → sign-in → second first-run flow, which is the multi-account session area introduced by #613 (or the pinned NSH Android platform underneath it). It is not #618's mock runner: sign-in itself passes for both accounts against the loopback mock, and the mock log shows every request on `127.0.0.1:3008`.

## Files

- `run.log` / `report.md`: runner event log and report, machine home paths replaced by `<home>`.
- Per recipe folder `NN-name/`: `recording.mp4` screen recording, `receipt.json` the gpui-agent receipt, `shot-*.png` step screenshots, and for the failing recipe `failure.png` + `failure-tree.json` (note `new-tp-save` is half-outside the viewport there).
