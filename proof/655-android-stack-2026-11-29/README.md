# Android two-account proof for issue #655, stacked head

Date: 2026-11-29. Driver: gpui-agent-cli 0.5.0 on Android emulator `emulator-5554`; mock account only on loopback `127.0.0.1:3008` through `adb reverse`.

This is **failure evidence**, not a passing proof.

## Stack

- #613 base `feat/relay-filing-rooms-a3a`: `e25e012082440b53f86954c9fdfbb6dc4f4c6d10`
- #618 merged base `e2e/accounts-mock`: `48de7a0a0951fe96c85389fc71974219050c2de9`
- #655 cherry-pick before this evidence commit: `402a61c40979267d1365d57262b29dfea96e7a40`
- App build line in `run.log`: app `402a61c4`, NSH `8c78cfd6`, cargo 1.99.0, target folder `~/BuwizNsh/target-nsh-655`

## What was proven before the recipe failure

The runner started the loopback mock, added only `adb reverse tcp:3008`, cleared the Android host app with `pm clear com.longbridge.nsh.host`, pinned the private `dev.env`, built the stacked Android app at the pinned NSH runtime, launched it, and proved the Android device marker at the per-run folder:

`/data/data/com.longbridge.nsh.host/files/nsh/dev.goldcoders.bir/test-data/e2e-android-20261129-062039-f9e2326c/.ebirforms-test-device.json`

The run log records `rooms-mode Android device marker proved` before any recipe ran.

## Per-case result

| Case | Result |
|---|---|
| `a-sign-in` | **FAIL** at step 7, `type gate-code-boxes $code_1`: `node 164 is not a text input` |
| `a-home-profile-draft-out` | not run because `a-sign-in` is required |
| `b-sign-in` | not run because `a-sign-in` is required |
| `b-home-neither-own-out` | not run because `a-sign-in` is required |
| `a-sign-in-again` | not run because `a-sign-in` is required |
| `a-home-sees-own` | not run because `a-sign-in` is required |

Failure classification: this is a defect in the #655 proof recipe's Android targeting, not evidence that the `BIR_DEVICE_DIR` seam failed. The semantic tree does contain a textbox named `Sign-in code, 6 digits` as a child of the `gate-code-boxes` container, but the recipe types at the container test id itself. gpui-agent resolves that test id to the container and refuses because it is not a text input.

## Files

- `report.md` / `run.log`: runner report and event log, with machine home paths replaced by `<home>`.
- `a-sign-in-failure.png`: screenshot at the failing step.
- `a-sign-in-recording.mp4`: Android screen recording of the attempted sign-in recipe.
- `a-sign-in-failure-tree.json`: semantic tree at failure. Node `n3` is the child textbox named `Sign-in code, 6 digits` under the `gate-code-boxes` container.

## Harness note

The direct Ubuntu 22.04 host cannot link/run this NSH host userland; the Android run used the repository-generated Ubuntu 24.04 wrapper around only `just nsh-run-agent`. The proof target, pin, safety environment, emulator, loopback mock and recipe driver were unchanged. The first direct attempt never reached the app or any recipe because the host lacked GStreamer development files; those were installed and the incomplete attempt is not evidence of app behavior.
