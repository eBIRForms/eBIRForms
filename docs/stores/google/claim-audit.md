# Google Play claim audit

Audit base: `origin/main` `5ed1361b`. Re-audited for the practice server-refusal at `5ed1361b`. `TRUE` means directly backed by this repository; `UNPROVABLE` means server/store-owner behavior outside this repository.

| Claim | Where stated | Evidence | Verdict |
|---|---|---|---|
| Android package identity/capabilities | `listing.md`; `data-safety.md` | Play bundle checks allow only `INTERNET` and `POST_NOTIFICATIONS` at `scripts/android_bundle.py:31`, and target Android 8.0+/API 36 per `docs/platforms/android.md:12-17` | TRUE |
| Play package does not self-update | `data-safety.md` context | `scripts/android_bundle.py` removes the updater for Play at `docs/platforms/android.md:17`; the updater never starts on a phone per the same line | TRUE |
| Offline-first local profiles/drafts/filings/settings/lock | `listing.md` | taxpayer profile model at `crates/bir-core/src/profile.rs:474` | TRUE |
| Nothing is sent until Queue | `listing.md` | queued-row worker/send split and ticket/submission calls at `crates/bir-submit/src/client.rs:971` and `crates/bir-submit/src/client.rs:996` | TRUE |
| App seals on device; Buwiz returns receipt | `listing.md` | client sealing/submission at `crates/bir-submit/src/client.rs:996`; server-side internals are outside repo | TRUE for app side; UNPROVABLE for server internals |
| Mailbox read direct from device | `listing.md` | direct IMAP at `crates/bir-core/src/email/fetcher.rs:80`; read-only INBOX at `crates/bir-core/src/email/fetcher.rs:478`; sender filter at `crates/bir-core/src/email/fetcher.rs:486` | TRUE |
| Device PIN lock | `listing.md`, `review-notes.md` | PIN lock at `nsh/screens/auth/LockPage.tsx:77` | TRUE |
| Review sign-in strings | `review-notes.md` | `nsh/screens/auth/signInCards.tsx:17-24`; PIN page `nsh/screens/auth/SetPinPage.tsx:41`; setup choice `nsh/screens/auth/Setup.tsx:44` | TRUE |
| Android Forgot PIN cannot complete a reset in this build | `review-notes.md` | `nsh/src/os_login.rs:36-44` names Android as without its kit route; non-Apple/non-Windows `platform_prove_owner` answers `Unavailable` at `nsh/src/os_login.rs:232-240`. The backend’s email-proof reset rule is `crates/bir-app-api/src/owner_lock_module.rs:1185-1216`. | TRUE at audit base |
| Practice review Queue outcome | `review-notes.md` | the send is offered to the sending service as a ticket probe (TIN, form, period and a hash of the return; never the return itself, never sealed or uploaded) and the server's `account_practice` answer is shown: `crates/bir-core/src/relay.rs:683` `practice_send_refusal`, probe at `crates/bir-submit/src/client.rs:855`, sentence at `crates/bir-core/src/relay.rs:636` | TRUE |
| Collection types in data answers | `data-safety.md` | install/device registration `crates/bir-core/src/install_id.rs:1` and `crates/bir-submit/src/client.rs:691`; form identity fields `crates/bir-core/src/forms/form_1601c_xml.rs:66-100`; DOB `crates/bir-core/src/forms/form_1701q_xml.rs:284` | TRUE |
| No analytics/tracking/sale | `data-safety.md` | no analytics or remote logging sender found; logs are local with retention default at `crates/bir-core/src/log_files.rs:23` | TRUE for app; UNPROVABLE for server operations |
| Server retention/deletion/processors | `data-safety.md` | outside this app repository | UNPROVABLE |
