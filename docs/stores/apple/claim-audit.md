# Claim audit for Apple store text and privacy answers

Audit base: `origin/main` `772ee91a` (`772ee91ae2827f58b3bc87033dbad7ad89631bd0`), re-audited row by row after the PIN-reset notes correction; the previous audit was at `5ed1361b`. `TRUE` means directly backed by the app repository at the audit base. `CHANGED` means the claim as audited at `5ed1361b` no longer matches the app and the row is rewritten. `UNPROVABLE` means the claim depends on Buwiz's server, a processor, App Store Connect, or the exact unreleased 1.0.0 artifact. No App Store Connect page was opened.

## Listing description and promotional text

| Claim | Evidence at `772ee91a` | Verdict |
|---|---|---|
| “Prepare, validate, print and file Philippine BIR returns” on iPhone, iPad and Mac | Form payloads serialize through `crates/bir-core/src/form.rs` and `bir_xml.rs`; validation and print paths are in `crates/bir-core` and `crates/bir-print`; iOS families are in `nsh/nsh.json:42`; macOS/iOS store packaging is in `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Profiles, drafts, filings, settings and the app lock are stored in the app's own device storage | Profile fields are local model data in `crates/bir-core/src/profile.rs:474`; macOS/iOS data folders are in `crates/bir-core/src/platform/`; PIN hashes are local lock state. | TRUE |
| Preparing, checking and printing work offline after sign-in | The send worker runs only for queued rows in `crates/bir-core/src/background_cron.rs`; editing, validation and print preparation are local paths. Account renewal still contacts Buwiz at startup/sign-in as the privacy policy says. | TRUE |
| Nothing is sent merely by editing, checking or printing; filing starts when Queue is pressed | The worker builds and sends the payload only after a queue transition; sealing at `crates/bir-submit/src/client.rs:1014`. | TRUE |
| Queue files through Buwiz for a real account | Release routing selects the Buwiz relay in `crates/bir-core/src/transport.rs:282,638`; the ticket/envelope/receipt client flow is in `crates/bir-submit/src/client.rs`. | TRUE for the app side; server internals are UNPROVABLE here |
| The app seals the return on the device and Buwiz returns a signed receipt | Sealing is `crates/bir-submit/src/client.rs:1014` (`seal::seal` with the key from `:796`); receipt signature verification is in the same client. | TRUE for the app side |
| Receipt tracking uses the chosen mailbox's app password and reads that mailbox from the device, not through Buwiz | Direct IMAP/TLS is `crates/bir-core/src/email/fetcher.rs:80`; it opens `INBOX` read-only and searches the BIR sender. | TRUE |
| A device PIN protects the locked app; Face ID or Touch ID can unlock where enabled, with PIN fallback | Lock page at `nsh/screens/auth/LockPage.tsx:128`; biometric labels at `:10-14` and the settings row at `nsh/screens/settings/Security.tsx:59-60`; Apple owner proof through LAContext at `nsh/src/os_login.rs:36-40`. | TRUE |
| 43 official-package forms, validation, frozen print sheets, amendments, filing status and deadlines | Form registry/counts are under `forms/` and `crates/bir-core`; print sheets are `html-frozen/` and `crates/bir-print`; filing statuses and calendar are product code. | TRUE |
| Promotional text length | The promotional text is 164 characters, within App Store Connect's 170-character field. | TRUE |

The listing does **not** say that drafts never leave the device. It says drafts stay on the device, while Queue sends the return through Buwiz, which matches the implementation.

## Reviewer notes: quoted screen text, word for word

Every quoted string below was checked against `nsh/` at `772ee91a`.

| Quoted text | Exact source | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” | `nsh/screens/auth/signInCards.tsx:17` (`TAGLINE`) | TRUE |
| “Continue with email” | `nsh/screens/auth/signInCards.tsx:18` (`START_BUTTON`) | TRUE |
| “Enter your email” | `nsh/screens/auth/signInCards.tsx:20` (`EMAIL_TITLE`) | TRUE |
| “Check your email” | `nsh/screens/auth/signInCards.tsx:24` (`CODE_TITLE`) | TRUE |
| “Set a PIN for this device” | `nsh/screens/auth/SetPinPage.tsx:41` | TRUE |
| “Done” | `nsh/screens/auth/SetPinPage.tsx:55` | TRUE |
| “Unlock eBIRForms” | `nsh/screens/auth/LockPage.tsx:128` | TRUE |
| “Forgot PIN?” | `nsh/screens/auth/LockPage.tsx:156` | TRUE |
| “Not you? Sign out” | `nsh/screens/auth/LockPage.tsx:169` | TRUE |
| “We sent a 6-digit reset code to” | `nsh/screens/auth/LockPage.tsx:159` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx:44` | TRUE |
| “Check” | `nsh/screens/form/FormPage.tsx:436` | TRUE |
| “Print preview” | `nsh/screens/form/FormPage.tsx:425` | TRUE |
| “Queue” | `nsh/screens/form/FormPage.tsx:447` | TRUE |

The notes say typed invented values save automatically; they no longer name a nonexistent “Save draft” control. The visible saved state is “✓ Saved” at `nsh/screens/form/FormPage.tsx:369`.

## Reviewer notes: account, PIN and Queue behavior

| Claim | Evidence at `772ee91a` | Verdict |
|---|---|---|
| Sign-in uses the review account email plus a six-digit code, with the code only in App Store Connect sign-in fields | Email start/verify requests are `crates/bir-core/src/email_sign_in.rs`; the notes contain no code. | TRUE |
| First PIN setup uses Set PIN twice and later unlock uses the same PIN | `SetPinPage.tsx` and `LockPage.tsx` implement those screens. | TRUE |
| Forgot PIN reset route as the notes describe it: the device may first ask the owner proof (Touch ID, Face ID or the device passcode), which can be confirmed or cancelled; the app then either opens Set PIN directly or emails a 6-digit reset code entered on the same page; the new PIN opens the app without being typed again | The proof-first-then-code flow is `nsh/screens/auth/LockPage.tsx:75-99` with `startReset`/`verifyReset` at `nsh/shell/app.ts:524-547`; the owner proof is `nsh/shell/app.ts:495-513`; after `set_owner_pin` the shell itself calls `verify_owner_pin` at `nsh/shell/app.ts:473`, so the PIN is not typed again. The notes deliberately describe no mechanism (permits, sign-in runs): only what a reviewer sees. | CHANGED — was "a fresh email sign-in permits exactly one owner-proof PIN reset; a device-owner prompt alone never resets the PIN": that mechanism description is not what a reviewer can rely on (the permit is time- and generation-bound), and the notes no longer describe any mechanism |
| Queue starts the real filing path for the review account | Practice sends call `practice_send_refusal` from the real worker in `crates/bir-core/src/background_cron.rs:1233` (and the parallel form-specific paths at `:851` and `:1629`). | TRUE |
| Buwiz is asked for permission and refuses the practice account before the return is sealed or handed to the sending service | `crates/bir-core/src/relay.rs:681-683` says the server may be asked for the ticket refusal but the return is never sealed or uploaded. | TRUE |
| The quoted refusal sentence is exact, and it is the server's answer | `crates/bir-core/src/relay.rs:636` carries: “This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.”; the server fixture is `crates/bir-submit/tests/fixtures/contract-error-account-practice.json:2`; the UI-facing stored reason appends `(account_practice)` per `crates/bir-submit/src/client.rs:2464`. | TRUE |
| Nothing reaches the BIR for the practice account | The refusal happens before sealing/upload; the regression `a_practice_worker_asks_only_the_ticket_endpoint_and_never_simulates_success` at `crates/bir-core/src/background_cron.rs:9172` covers the worker decision. | TRUE for the app-side path; the exact server implementation is UNPROVABLE here |
| Nothing in the Apple store text says the app only simulates sending | The old client-side dry-run wording was removed from `review-notes.md`, `README.md`, `PRIVACY_POLICY.md`, and this audit. Remaining dry-run mentions describe the development dry run or the fact that no return reaches BIR, not an app-wide simulation. | TRUE after this correction |

## App Privacy answer sheet and privacy policy URL

`docs/stores/apple/privacy-answers.md` sets privacy policy URL `https://ebirforms.buwiz.com/privacy` for both iOS and macOS owner steps (#571 box 3). The answer sheet matches `assets/ios/PrivacyInfo.xcprivacy` at `772ee91a`: tracking is false; the same nine collected types are listed; each is purpose App Functionality, linked to the person, and not used for tracking. Required-reason API entries are correctly excluded from collection answers.

The privacy policy is linked from the listing. Its practice-account wording now matches the implementation: the real filing path starts, Buwiz receives only the permission/ticket request, refuses permission, and the return itself is not sealed or sent onward. Server-side retention and processor behavior remain `UNPROVABLE` from this repository and are not newly certified here.

## Removed claims

- “A fresh email sign-in permits exactly one owner-proof PIN reset; a device-owner prompt alone never resets the PIN” as the description of what the notes tell the reviewer (audit base `5ed1361b`): removed because the notes no longer describe the mechanism at all, and the permit is time- and generation-bound, so the sentence as written was not reliable for a reviewer; see the rewritten row above. The underlying regression test still exists at `crates/bir-app-api/src/owner_lock_module.rs:1864` — what changed is what the notes say, not the code.

## Remaining owner-only steps

Enter the final listing text, reviewer notes, privacy policy URL and App Privacy answers in App Store Connect against the exact v1.0.0 artifact, then publish them. This audit enters nothing and submits nothing.
