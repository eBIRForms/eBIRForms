# Microsoft Store claim audit

Audit base: `origin/main` `772ee91a` (`772ee91ae2827f58b3bc87033dbad7ad89631bd0`), re-audited row by row after the PIN-reset notes correction; the previous audit was at `5ed1361b`. `TRUE` means directly backed by this repository at the audit base; `CHANGED` means the claim as audited at `5ed1361b` no longer matches the app and the row is rewritten; `UNPROVABLE` means server/store-owner behavior outside this repository.

| Claim | Where stated | Evidence at `772ee91a` | Verdict |
|---|---|---|---|
| Windows desktop package identity/capabilities | `listing.md`; `data-safety.md` | MSIX declares `internetClient` and full trust at `assets/windows/AppxManifest.xml:47-48` | TRUE |
| Store package does not self-update | `data-safety.md` context | Store marker/read at `nsh/src/desktop.rs:275-278`; Windows page states the store behavior at `docs/platforms/windows.md:45` | TRUE |
| Offline-first local profiles/drafts/filings/settings/lock | `listing.md` | taxpayer profile model at `crates/bir-core/src/profile.rs:474` | TRUE |
| Nothing is sent until Queue | `listing.md` | the worker builds and sends only after a queue transition; sealing at `crates/bir-submit/src/client.rs:1014`, ticket probe at `crates/bir-submit/src/client.rs:855` | TRUE |
| App seals on device; Buwiz returns receipt | `listing.md` | on-device sealing at `crates/bir-submit/src/client.rs:1014`; server-side internals are outside repo | TRUE for app side; UNPROVABLE for server internals |
| Mailbox read direct from device | `listing.md` | direct IMAP at `crates/bir-core/src/email/fetcher.rs:80`; read-only INBOX and sender filter in the same file | TRUE |
| Windows Hello exists where enabled, PIN fallback | `listing.md`, `review-notes.md` | biometric settings row at `nsh/screens/settings/Security.tsx:59-60`; Windows Hello prompt path in `nsh/src/os_login.rs` (`UserConsentVerifier`); PIN lock page at `nsh/screens/auth/LockPage.tsx:128` | TRUE |
| Review sign-in strings | `review-notes.md` | `nsh/screens/auth/signInCards.tsx:17-24`; PIN page `nsh/screens/auth/SetPinPage.tsx:41`; setup choice `nsh/screens/auth/Setup.tsx:44` | TRUE |
| Windows Forgot PIN reset | `review-notes.md` | pressing Forgot PIN? first offers the Windows Hello owner proof; the reset completes either directly to Set PIN or through the emailed 6-digit reset code entered on the same page — "We sent a 6-digit reset code to …" at `nsh/screens/auth/LockPage.tsx:159`, `startReset`/`verifyReset` at `nsh/shell/app.ts:524-547`, the owner-proof-first flow at `nsh/shell/app.ts:495-513`; neither a fresh email sign-in nor Windows Hello is required, and the shell opens the app with the new PIN itself at `nsh/shell/app.ts:473` | CHANGED — was "requires Windows Hello and a fresh email sign-in" and "cannot complete without Hello": false at `772ee91a`, the emailed code completes the reset from the lock page |
| Practice review Queue outcome | `review-notes.md` | the send is offered to the sending service as a ticket probe and the server's `account_practice` answer is shown: `crates/bir-core/src/relay.rs:681-683`, probe at `crates/bir-submit/src/client.rs:855`, sentence at `crates/bir-core/src/relay.rs:636` | TRUE |
| Collection types in data answers | `data-safety.md` | install/device registration `crates/bir-core/src/install_id.rs:1` and `crates/bir-submit/src/client.rs:691`; form identity fields `crates/bir-core/src/forms/form_1601c_xml.rs:66-100`; DOB `crates/bir-core/src/forms/form_1701q_xml.rs:284` | TRUE |
| No analytics/tracking/sale | `data-safety.md` | no analytics or remote logging sender found; logs are local with retention default at `crates/bir-core/src/log_files.rs:23` | TRUE for app; UNPROVABLE for server operations |
| Server retention/deletion/processors | `data-safety.md` | outside this app repository | UNPROVABLE |

## Removed claims

- "Windows Forgot PIN reset requires Windows Hello and a fresh email sign-in" and "if Windows Hello is unavailable, this build cannot complete the reset on Windows" (audit base `5ed1361b`): removed because false at `772ee91a` — see the rewritten row above.
