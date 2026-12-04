# PIN-reset background/relaunch drive

Tested tree: `/Users/devin/repos/buwiz-forms-job530reset`, branch `devin/530-pin-reset`, HEAD `b52efc73d51841645336cc4bab1d6ee132e6a8f6`.

Safety: loopback mock accounts only, invented example.com accounts, scratch databases/device folders, no keychain, dry-run SFTP, no production account/relay/BIR, no Queue/Send/Submit. `BIR_AUTH_BYPASS` was omitted.

Devices:
- iPhone 17 Pro Max, iOS 26.5 simulator, UDID `7C015B03-B695-4CD3-952F-096E57D7EE65`
- iPad Pro 13-inch (M5), iOS 26.5 simulator, UDID `A6575975-368D-4409-B8ED-11CE4A9C8B1C`
- macOS desktop host on this machine

## Test-only scaffolding left uncommitted

The working tree has local, uncommitted scratch recipes under `agent-recipes/e2e/pin-reset-*` and a 4-line test-only `scripts/e2e/runner.py` scaffold. The scaffold does two things:

1. lets `E2E_IOS_BACKGROUND_SECONDS` choose the external background wait;
2. when `E2E_IOS_FOREGROUND_SIMCTL=1`, foregrounds with `xcrun simctl launch <udid> com.longbridge.nsh.host` instead of the runner's default stop+agent-relaunch.

This was necessary because the checked-in runner's `system.foreground` path deliberately stops and relaunches the app. That is a termination/relaunch test, not a person merely returning from background. A direct `simctl launch` of the still-running foregrounded app was first verified to return the same PID; in the matrix logs the PID also stayed identical across background/return.

Nothing was committed or pushed.

## Results

| row | result | panel after return? | reset completed? | evidence |
|---|---|---|---|---|
| iPhone, 30 s background, cycle 1 | pass | yes | yes, correct mailed code -> Set PIN -> Home | `iphone-30s-final/` |
| iPhone, 30 s background, cycle 2 | pass | yes | yes | `iphone-30s-final/` |
| iPhone, 30 s background, cycle 3 | pass | yes | yes | `iphone-30s-final/` |
| iPhone, 180 s background | pass | yes | yes | `iphone-180s/` |
| iPad, 30 s background, cycle 1 | pass | yes | yes | `ipad-30s/` |
| iPad, 30 s background, cycle 2 | pass | yes | yes | `ipad-30s/` |
| iPad, 30 s background, cycle 3 | pass | yes | yes | `ipad-30s/` |
| iPad, 180 s background | pass | yes | yes | `ipad-180s/` |
| iPhone, terminated while backgrounded then relaunched | behavior demonstrated | no | not with the old request; a new mock request can finish | `iphone-kill-reopen/` |
| macOS, Hide then reactivate (closest available Dock-hide surrogate) | partial | yes | untested: control-plane focus failure when typing after reactivate | `macos-hide-r2/` |

Suite report rows count `sign-in-mock` plus the drive recipe, so the passing iPhone/iPad reports say `2 pass`; within the 30-second recipe all three cycles passed.

## Exact behavior established

### Plain background/return

The code panel is not lost by a plain background/return. On both iPhone and iPad, after 30 seconds or 180 seconds away, the same code panel is visible. The correct deterministic mock code for the original request verifies, the Set PIN page appears, the new PIN is accepted, and the app returns Home/frame.

The logs prove this was not a relaunch: the same `com.longbridge.nsh.host` PID returned each time, for example PID `4317` across all three iPhone 30-second cycles.

Therefore the branch fix for plain background/return loss is not needed: there is no blocker in rows 1 or 2.

### Terminated in background/relaunch

The reset panel is lost after the process is stopped while backgrounded and the app is relaunched. The person sees the ordinary lock page: masked account, PIN boxes, Forgot PIN, Not you? Sign out, and no reset-code panel.

Pressing Forgot PIN again currently causes the mock to issue a second reset code mail and a second live request. The old code is rejected with `That reset code is not right.` because the host's new in-memory pending request is the second request; the new code then verifies and the reset can finish. The mock log for the kill/relaunch run shows two `Your eBIRForms PIN reset code` mails before the notice mail.

Against the real server rule stated for #1120 (one live code per device, five-minute code life), the second start should instead be `code_already_sent` with the remaining seconds. Because the host's request id is only process memory, the person cannot continue with the already mailed code after relaunch. They would have to wait out the remaining life of the first code before asking again: up to five minutes, and roughly three and a half minutes in this run's timing.

## Static causes

- `crates/bir-app-api/src/cloud_pin_reset.rs:33`: `static PENDING: Mutex<Option<PendingReset>>` is process memory only.
- `cloud_pin_reset.rs:113-130`: an existing live pending request is reused only while the same process lives; start errors become `unavailable`.
- `cloud_pin_reset.rs:144-148`: verification without that in-memory pending request is unavailable.
- `crates/bir-core/src/mock_account.rs:1211-1255`: the mock currently always creates another request/code and uses `600` seconds; it does not model one live code per device or the requested five-minute life.

## Needed changes, not implemented

No immediate branch fix is required for plain background/return because those rows pass. For termination/relaunch, the eventual fix still needs more than UI state restoration: the pending request id/expiry/server/account binding must survive process death in scratch-safe device storage, and the lock page needs a readback that exposes only masked account and seconds left, never the code. Otherwise a relaunch cannot use the live server-side request. Separately, the mock must model `code_already_sent`, one live code per device, and a five-minute code life before the real-server behavior can be proved.

The runner also needs a first-class distinction between person-return foregrounding and termination/relaunch; the current checked-in `system.foreground` is intentionally a stop+agent-relaunch path.

## macOS caveat

macOS `Cmd+H` hide/reactivate kept the reset-code panel visible, proven by `macos-hide-r2/02-pin-reset-hide-macos/slice-3-shots/002-code-after.png`. Completing the code after reactivation could not be proven because gpui-agent could not focus the PIN cells (`nothing has it`) even after an added settle wait and explicit click. This may be a control-plane activation limitation; it is not evidence that the panel was lost. The live macOS menu catalog did not expose a true File > Close Window action to the driver, so this was Hide/reactivate rather than literal red-button close.

## Key artifacts

- Recording: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/iphone-kill-relaunch.mp4`
- iPhone 30 s panel after third return: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/iphone-30s-code-panel-after-third-return.png`
- iPhone 180 s panel after return: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/iphone-180s-code-panel-after-return.png`
- iPhone lock after relaunch, panel lost: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/iphone-lock-after-relaunch-panel-lost.png`
- Old code rejected against new post-relaunch request: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/iphone-old-code-rejected-new-request.png`
- macOS panel after hide/reactivate: `/Users/devin/job530reset-evidence/background-drive/proof-media-1120/macos-hide-code-panel-after-return.png`

Logs are beside this report as `<row>.log`, with full runner output in each row folder.

## Cleanup

`/Users/devin/BuwizNsh/target-job530reset` was deleted after testing. Scratch simulators were shut down. Disk recovered to about 12 GiB free.
