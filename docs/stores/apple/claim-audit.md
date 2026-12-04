# Claim audit for Apple store text and privacy answers

Audit base: `origin/main` `5ed1361b` (`5ed1361bed8b9bdef425fb8eb805e13922568273`). `TRUE` means directly backed by the app repository at that commit. `UNPROVABLE` means the claim depends on Buwiz's server, a processor, App Store Connect, or the exact unreleased 1.0.0 artifact. No App Store Connect page was opened.

## Listing description and promotional text

| Claim | Evidence at `5ed1361b` | Verdict |
|---|---|---|
| “Prepare, validate, print and file Philippine BIR returns” on iPhone, iPad and Mac | Form payloads serialize through `crates/bir-core/src/form.rs` and `bir_xml.rs`; validation and print paths are in `crates/bir-core` and `crates/bir-print`; iOS families are in `nsh/nsh.json`; macOS/iOS store packaging is in `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Profiles, drafts, filings, settings and the app lock are stored in the app's own device storage | Profile fields are local model data in `crates/bir-core/src/profile.rs`; macOS/iOS data folders are in `crates/bir-core/src/platform/`; PIN hashes are local lock state. | TRUE |
| Preparing, checking and printing work offline after sign-in | The send worker runs only for queued rows in `crates/bir-core/src/background_cron.rs`; editing, validation and print preparation are local paths. Account renewal still contacts Buwiz at startup/sign-in as the privacy policy says. | TRUE |
| Nothing is sent merely by editing, checking or printing; filing starts when Queue is pressed | The worker builds and sends the payload only after a queue transition; `RelaySession::store` is the relay send path. | TRUE |
| Queue files through Buwiz for a real account | Release routing selects the Buwiz relay in `crates/bir-core/src/transport.rs`; the ticket/envelope/receipt client flow is in `crates/bir-submit/src/client.rs`. | TRUE for the app side; server internals are UNPROVABLE here |
| The app seals the return on the device and Buwiz returns a signed receipt | Sealing and envelope submission are in `crates/bir-submit/src/client.rs`; receipt signature verification is there too. | TRUE for the app side |
| Receipt tracking uses the chosen mailbox's app password and reads that mailbox from the device, not through Buwiz | Direct IMAP/TLS is `crates/bir-core/src/email/fetcher.rs`; it opens `INBOX` read-only and searches the BIR sender. | TRUE |
| A device PIN protects the locked app; Face ID or Touch ID can unlock where enabled, with PIN fallback | Lock screen and biometric/fallback implementation are `nsh/screens/auth/LockPage.tsx`, `nsh/screens/settings/Security.tsx`, and the owner-lock module. | TRUE |
| 43 official-package forms, validation, frozen print sheets, amendments, filing status and deadlines | Form registry/counts are under `forms/` and `crates/bir-core`; print sheets are `html-frozen/` and `crates/bir-print`; filing statuses and calendar are product code. | TRUE |
| Promotional text length | The promotional text is 164 characters, within App Store Connect's 170-character field. | TRUE |

The listing does **not** say that drafts never leave the device. It says drafts stay on the device, while Queue sends the return through Buwiz, which matches the implementation.

## Reviewer notes: quoted screen text, word for word

Every quoted string below was checked against `nsh/` at `5ed1361b`.

| Quoted text | Exact source | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” | `nsh/screens/auth/signInCards.tsx:17` (`TAGLINE`) | TRUE |
| “Continue with email” | `nsh/screens/auth/signInCards.tsx:18` (`START_BUTTON`) | TRUE |
| “Enter your email” | `nsh/screens/auth/signInCards.tsx:20` (`EMAIL_TITLE`) | TRUE |
| “Check your email” | `nsh/screens/auth/signInCards.tsx:24` (`CODE_TITLE`) | TRUE |
| “Set a PIN for this device” | `nsh/screens/auth/SetPinPage.tsx:41` | TRUE |
| “Done” | `nsh/screens/auth/SetPinPage.tsx:55` | TRUE |
| “Unlock eBIRForms” | `nsh/screens/auth/LockPage.tsx:77` | TRUE |
| “Forgot PIN?” | `nsh/screens/auth/LockPage.tsx:99` | TRUE |
| “Not you? Sign out” | `nsh/screens/auth/LockPage.tsx:103` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx:44` | TRUE |
| “Check” | `nsh/screens/form/FormPage.tsx:427` | TRUE |
| “Print preview” | `nsh/screens/form/FormPage.tsx:416` | TRUE |
| “Queue” | `nsh/screens/form/FormPage.tsx:438` | TRUE |

The notes say typed invented values save automatically; they no longer name a nonexistent “Save draft” control. The visible saved state is “✓ Saved” at `nsh/screens/form/FormPage.tsx:360`.

## Reviewer notes: account, PIN and Queue behavior

| Claim | Evidence at `5ed1361b` | Verdict |
|---|---|---|
| Sign-in uses the review account email plus a six-digit code, with the code only in App Store Connect sign-in fields | Email start/verify requests are `crates/bir-core/src/email_sign_in.rs`; the notes contain no code. | TRUE |
| First PIN setup uses Set PIN twice and later unlock uses the same PIN | `SetPinPage.tsx` and `LockPage.tsx` implement those screens. | TRUE |
| A fresh email sign-in permits exactly one owner-proof PIN reset; a device-owner prompt alone never resets the PIN | Covered by `owner_lock_module.rs` tests named in the previous audit; shell wiring is `nsh/shell/app.ts`. | TRUE |
| Queue starts the real filing path for the review account | Practice sends call `practice_send_refusal` from the real worker in `crates/bir-core/src/background_cron.rs:1209` (and the parallel form-specific paths). | TRUE |
| Buwiz is asked for permission and refuses the practice account before the return is sealed or handed to the sending service | `crates/bir-core/src/relay.rs:681-690` says the server may be asked for the ticket refusal but the return is never sealed or uploaded. | TRUE |
| The quoted refusal sentence is exact | `crates/bir-core/src/relay.rs:636` and tests at `relay.rs:1002`, `relay.rs:1037`, and `background_cron.rs:9110` carry: “This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.” The UI-facing stored reason appends `(account_practice)`. | TRUE |
| Nothing reaches the BIR for the practice account | The refusal happens before sealing/upload; the regression `a_practice_worker_asks_only_the_ticket_endpoint_and_never_simulates_success` covers the worker decision. | TRUE for the app-side path; the exact server implementation is UNPROVABLE here |
| Nothing in the Apple store text says the app only simulates sending | The old client-side dry-run wording was removed from `review-notes.md`, `README.md`, `PRIVACY_POLICY.md`, and this audit. Remaining dry-run mentions describe the development dry run or the fact that no return reaches BIR, not an app-wide simulation. | TRUE after this correction |

## App Privacy answer sheet and privacy policy URL

`docs/stores/apple/privacy-answers.md` sets privacy policy URL `https://ebirforms.buwiz.com/privacy` for both iOS and macOS owner steps (#571 box 3). The answer sheet matches `assets/ios/PrivacyInfo.xcprivacy` at `5ed1361b`: tracking is false; the same nine collected types are listed; each is purpose App Functionality, linked to the person, and not used for tracking. Required-reason API entries are correctly excluded from collection answers.

The privacy policy is linked from the listing. Its practice-account wording now matches the implementation: the real filing path starts, Buwiz receives only the permission/ticket request, refuses permission, and the return itself is not sealed or sent onward. Server-side retention and processor behavior remain `UNPROVABLE` from this repository and are not newly certified here.

## Remaining owner-only steps

Enter the final listing text, reviewer notes, privacy policy URL and App Privacy answers in App Store Connect against the exact v1.0.0 artifact, then publish them. This audit enters nothing and submits nothing.
