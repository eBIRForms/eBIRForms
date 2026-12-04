# #527 Windows notification facts — main `26455b3b`

Windows Server 2022 on `devinbox`; app commit exactly `26455b3bb8f93e58a3b21732ccd72f70c9c1532d`; NSH `88cc9f24`. Driven with gpui-agent, loopback mock accounts and a loopback mock relay, `EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`; `BIR_AUTH_BYPASS` was off because mock-account mode pins sign-in to the loopback mock. Never a live send.

## Driven result

`windows-20261204-105035` passed **14/14**. Account A created and queued a 2551Q; the runner's loopback mock relay accepted exactly one submission. A full-desktop recording covered queue, sign-out, account B sign-in, and the externally opened Action Center; the published evidence keeps the post-queue frames rather than the sign-in video, because the video can transiently show mock sign-in digits.

Facts visible in the recording and frames:

- `after-queue-desktop.png`: the only toast after Queue is the in-app banner **“Queued for background submission.”** inside the eBIRForms window. No Windows system toast is visible.
- `signout-modal-desktop.png`: the same in-app banner remains inside the window during sign-out. It is not an Action Center toast.
- `action-center-after-signout-account-b.png`: after A signed out and B was signing in, Action Center contains only the same pre-existing Docker/system entries as `action-center-baseline.png`; there is no eBIRForms entry, no PowerShell entry, and nothing from account A.
- No driven text in a Windows system notification carried a taxpayer name, TIN, form number, or period because no Windows system notification was delivered by the painted app.

The custom suite is `windows-notice-facts-mock.json`; the report, receipts, screenshots, mock-relay artifact, logs, and extracted desktop frames are in this folder.

## Every Windows system-notification posting path in code

All fixed OS-banner text is centralized in `crates/bir-core/src/notification.rs::banner_text`. The Windows post is `notify_rust::Notification::new().summary(title).body(body).show()` in the non-macOS/non-Linux/non-Android fallback. Delivery is additionally gated by `DELIVERY_ENABLED`, which starts false; the only production enable call is `crates/bir-app-api/src/agent/headless.rs` (`enable_desktop_delivery`). The painted NSH app does not call it, so these posts are suppressed in the painted app. No eBIRForms TypeScript/TSX code calls `Notifications.show`; the NSH system-notification bridge is not used for posting at this commit.

| Notice | Posting path / file | Exact system text (title `eBIRForms`) | Carries taxpayer data? | Tied to signed-in account? |
|---|---|---|---|---|
| Return sent, real | `crates/bir-core/src/background_cron.rs`: `finish_sent_queueable` line ~1822, `finish_sent_2551q` line ~2418, `finish_sent_1601c` line ~3198; all call `send_notice(ReturnSent { dry_run: false })` | `A return was sent. Open eBIRForms to see it.` | no | yes, posting is owner-gated by `SEND_CONTEXT` in `send_notice`; text/metadata do not identify the account |
| Test/dry-run return sent | same three files/call sites, with `dry_run: true` | `Test send. Nothing reached the BIR. Open eBIRForms to see it.` | no | yes, same owner gate |
| BIR confirmation arrived | `crates/bir-core/src/email/fetcher.rs` lines ~776-779 calls `send_notice(ConfirmationArrived)` after pending confirmation notices are recorded | `BIR's confirmation arrived. Open eBIRForms to see it.` | no | yes, same owner gate |
| Mail-check / attention | `crates/bir-core/src/email/fetcher.rs` lines ~993 and ~1040 call `notify_alert_if_newly_active`; `crates/bir-core/src/notification.rs` lines ~342-346 turns that into `send_notice(Attention)` | `Something needs your attention in eBIRForms.` | no | yes when raised by the background mail job's captured owner context |
| Unreadable taxpayer-profile attention | `crates/bir-core/src/db/profiles.rs` line ~647 calls `notify_alert_if_newly_active` | `Something needs your attention in eBIRForms.` | no | intended to use the same `send_notice` owner gate; outside a job context there is no owner context and the gate fails closed |
| Heartbeat test notice | `crates/bir-core/src/background_cron.rs` line ~402 calls `notification::notify(Heartbeat)` directly when a profile enables the test notification | `This is a test notification from eBIRForms.` | no | no `send_notice` owner gate; it is triggered from account-room profile state but does not re-check the current owner at posting time |

The detailed strings containing form/period/name/TIN in `submission_alert_text` and `confirmation_alert_text` are written to the app's internal Notifications/alerts, not to these OS banner templates.

## Withdrawal facts

`crates/bir-app-api/src/session.rs::finish_close` calls `bir_core::notification::withdraw_delivered_notifications()` when an owner session ends, and the NSH shell calls `Notifications.closeAll()` through `nsh/shell/systemNotifications.ts` when the cloud gate locks. But at this commit:

- the painted app posted no Windows system notification in the driven run;
- `bir-core`'s Windows implementation of `withdraw_delivered_notifications` is a no-op because `notify-rust` 4.18.0 has no Windows close verb;
- `notify-rust` also posts with the PowerShell AppUserModelID by default because eBIRForms does not set an app id;
- upstream pinned NSH's Windows backend does implement `close`/`closeAll` through WinRT `ToastNotificationManager.History.RemoveGroupedTagWithId` / `RemoveGroupWithId`, but eBIRForms does not post through `Notifications.show` at this commit.

## Required table

| Notice | Text | Carries taxpayer data | Withdrawn at sign-out | Shown under another account |
|---|---|---|---|---|
| Painted-app dry-run send | no Windows system toast delivered; only in-app `Queued for background submission.` | no system text delivered | no delivered toast existed; core Windows withdrawal is a no-op | no |
| Headless/core real send, if delivery enabled | `A return was sent. Open eBIRForms to see it.` | no | no, core Windows withdrawal is a no-op | not tied in toast content; posting is owner-gated, but any already-delivered Windows toast is not withdrawn at switch |
| Headless/core dry-run send, if delivery enabled | `Test send. Nothing reached the BIR. Open eBIRForms to see it.` | no | no | not tied in toast content; posting is owner-gated, but any already-delivered Windows toast is not withdrawn at switch |
| Headless/core confirmation, if delivery enabled | `BIR's confirmation arrived. Open eBIRForms to see it.` | no | no | not tied in toast content; posting is owner-gated, but any already-delivered Windows toast is not withdrawn at switch |
| Headless/core attention/mail check, if delivery enabled | `Something needs your attention in eBIRForms.` | no | no | not tied in toast content; posting is owner-gated, but any already-delivered Windows toast is not withdrawn at switch |
| Headless/core heartbeat, if delivery enabled | `This is a test notification from eBIRForms.` | no | no | not owner-gated at posting and not withdrawn at switch |

**Windows API answer:** yes, Windows can withdraw a delivered toast through `ToastNotificationManager.History` (`RemoveGroupedTagWithId` / `RemoveGroupWithId`), and pinned NSH implements that API, but the app's current Rust/headless `notify-rust` posting path cannot withdraw it on Windows.
