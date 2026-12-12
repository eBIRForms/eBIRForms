# Google Play claim audit

Audit base: `origin/main` `772ee91a` (`772ee91ae2827f58b3bc87033dbad7ad89631bd0`), re-audited row by row after the PIN-reset notes correction; the previous audit was at `5ed1361b`. `TRUE` means directly backed by this repository at the audit base; `CHANGED` means the claim as audited at `5ed1361b` no longer matches the app and the row is rewritten; `UNPROVABLE` means server/store-owner behavior outside this repository.

| Claim | Where stated | Evidence at `772ee91a` | Verdict |
|---|---|---|---|
| Android package identity/capabilities | `listing.md`; `data-safety.md` | Play bundle checks allow only `INTERNET` and `POST_NOTIFICATIONS` at `scripts/android_bundle.py:31`; target Android 8.0+/API 36 per `docs/platforms/android.md:12-17` | TRUE |
| Play package does not self-update | `data-safety.md` context | `scripts/android_bundle.py prepare` removes `nsh-updater.json` per `docs/platforms/android.md:17` | TRUE |
| Offline-first local profiles/drafts/filings/settings/lock | `listing.md` | taxpayer profile model at `crates/bir-core/src/profile.rs:474` | TRUE |
| Nothing is sent until Queue | `listing.md` | the worker builds and sends only after a queue transition; sealing at `crates/bir-submit/src/client.rs:1014`, ticket probe at `crates/bir-submit/src/client.rs:855` | TRUE |
| App seals on device; Buwiz returns receipt | `listing.md` | on-device sealing at `crates/bir-submit/src/client.rs:1014` (`seal::seal` with the sealing key from `:796`); server-side internals are outside repo | TRUE for app side; UNPROVABLE for server internals |
| Mailbox read direct from device | `listing.md` | direct IMAP at `crates/bir-core/src/email/fetcher.rs:80`; read-only INBOX and sender filter in the same file | TRUE |
| Device PIN lock | `listing.md`, `review-notes.md` | PIN lock page at `nsh/screens/auth/LockPage.tsx:128` | TRUE |
| Review sign-in strings | `review-notes.md` | `nsh/screens/auth/signInCards.tsx:17-24`; PIN page `nsh/screens/auth/SetPinPage.tsx:41`; setup choice `nsh/screens/auth/Setup.tsx:44` | TRUE |
| Android Forgot PIN reset | `review-notes.md` | the emailed 6-digit reset code completes the reset on the lock page: "We sent a 6-digit reset code to …" at `nsh/screens/auth/LockPage.tsx:159` with the code entry at `:160`; `startReset`/`verifyReset` call `cloud_pin_reset_start`/`cloud_pin_reset_verify` at `nsh/shell/app.ts:524-547`; a verified code opens Set PIN, and the shell opens the app with the new PIN itself at `nsh/shell/app.ts:473`. Android has no device-owner proof: `ownerProofCanReset` is macOS/Windows/iOS only at `nsh/shell/app.ts:408-410` | CHANGED — was "cannot complete a reset in this build" (`nsh/src/os_login.rs` has no Android owner-proof route, which is still true, but the reset completes through the emailed code) |
| Practice review Queue outcome | `review-notes.md` | the send is offered to the sending service as a ticket probe (TIN, form, period and a hash of the return; never the return itself, never sealed or uploaded) and the server's `account_practice` answer is shown: `crates/bir-core/src/relay.rs:681-683` (`practice_send_refusal`; the return is never sealed or uploaded), probe at `crates/bir-submit/src/client.rs:855`, sentence at `crates/bir-core/src/relay.rs:636` | TRUE |
| Collection types in data answers | `data-safety.md` | install/device registration `crates/bir-core/src/install_id.rs:1` and `crates/bir-submit/src/client.rs:691`; form identity fields `crates/bir-core/src/forms/form_1601c_xml.rs:66-100`; DOB `crates/bir-core/src/forms/form_1701q_xml.rs:284` | TRUE |
| No analytics/tracking/sale | `data-safety.md` | no analytics or remote logging sender found; logs are local with retention default at `crates/bir-core/src/log_files.rs:23` | TRUE for app; UNPROVABLE for server operations |
| Server retention/deletion/processors | `data-safety.md` | outside this app repository | UNPROVABLE |

## Removed claims

- "Android Forgot PIN cannot complete a reset in this build" (audit base `5ed1361b`): removed because false at `772ee91a` — the server-side reset exists and the emailed code completes the reset on the lock page; see the rewritten row above.
