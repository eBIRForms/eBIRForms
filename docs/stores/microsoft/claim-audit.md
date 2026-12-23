# Claim audit for Microsoft Store text

Audit base: `origin/main` `be097c22` (`be097c2218de55c633c0d4df378b4a4b86a447c7`), with server behavior taken from the 1.0.2 relay/account protocol and PRs A1-A8/#1155. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Partner Center or operations fact. No Partner Center page was opened.

## Listing

| Claim | Evidence | Verdict |
|---|---|---|
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Search keywords exactly “BIR, eBIRForms, Philippines, tax, returns, filing, 2551Q” | `docs/stores/microsoft/listing.md` has exactly that keyword line. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Windows | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Windows packaging is in `scripts/package_nsh_windows.ps1` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. 39 can be filed from the app (`docs/FORMS.md`, Counts; `queue_submission` in `crates/bir-core/src/forms/support_level.rs`): 2200A, 2200AN, 2200M and 2200P cannot, and 2307 is only printed. | TRUE |
| Drafts/returns stay on the device and filing starts only at Queue | Local profile/draft rows are in `crates/bir-core`; the worker sends only after queueing and seals in `crates/bir-submit/src/client.rs`. | TRUE |
| Email-code sign-in, no password | `crates/bir-core/src/email_sign_in.rs`. | TRUE |
| Tax-profile registration details sync and come back on other devices | `crates/bir-core/src/account_profile_sync.rs` reads and applies account rows; complete versioned details writes/merges are the A8 protocol. | TRUE for the read side; PROTOCOL for the complete encrypted sync |
| Synced detail fields are encrypted before storage, while registered/trade names are also held with the TIN verification record; PINs/keys/mailbox secrets are not synced | The account protocol encrypts the details object at rest as `tax-profile-details` and keeps the two names on the TIN row. It refuses fields outside the explicit registration list. | PROTOCOL |
| Verification is optional for preparing; a TIN must be approved before filing | `nsh/screens/taxpayer/VerificationSection.tsx` says verification can be skipped for prepare/print; filing permission is account/TIN scoped. | TRUE |
| Verification photos/papers can be picked or handed to a phone, including ID papers and a selfie | `nsh/screens/taxpayer/VerificationSection.tsx` and `crates/bir-submit/src/verification.rs`. | TRUE |
| Papers are encrypted for storage; unsent drafts are deleted after 30 days | Verification-server protocol behavior. | PROTOCOL |
| Sharing is owner-controlled by invite or Ask to file; view cannot send, file can send while approved | Owner actions are in `nsh/screens/home/AccessRequests.tsx`; invite/ask/grant semantics are the A4 protocol. | TRUE for visible owner actions; PROTOCOL for full enforcement |
| The asker does not learn the owner's email; an invitee sees the inviter's email | A4 sharing protocol. | PROTOCOL |
| The listing makes no Buwiz confirmation-address, account-feed or confirmation-copy claim | Those parts ship in 1.0.2 but stay server-gated: the account-feed UI is merged A6 work (#1252) and the copy UI is A7 work (#1266, merging next), while production `TIN_MAIL` rollout is server-controlled outside this repository, so nothing of them shows until the account service turns them on. The privacy policy keeps the conditional data-use text for when it does. | TRUE for omission at the audit base |
| Receipt tracking can still read a user-chosen mailbox from the device | `crates/bir-core/src/email/fetcher.rs`. | TRUE |
| No analytics, advertising, crash reporting or usage tracking | No such sender exists in the repository; logging is local. | TRUE |
| Photos/files are used only for chosen verification papers | Windows verification uses file picking or the phone hand-off; verification controls are in `nsh/screens/taxpayer/VerificationSection.tsx`. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| “Buwiz Forms is the new name of eBIRForms” | `nsh/nsh.json` names the app and window `Buwiz Forms`; the exact Microsoft keyword line keeps `eBIRForms`. | TRUE |
| Account tax profiles can appear on other devices after sign-in | Merged #1170 (`19eeef711`) reads the account's tax profiles after sign-in/app start/refresh and creates missing local branch profiles while keeping locally typed fields. | TRUE for account-row sync; the complete registration-details write-back is A8 protocol behavior and is deliberately not claimed |
| TIN verification in the app is optional and uses photos or PDF papers | Merged #1165 (`55ab75df7`) adds the optional verification section, uploads and retry behavior. | TRUE |
| Sharing can be view-only or prepare/file, and Ask to file is owner-decided | Merged #1254 (`3e56cdd9b`) implements Ask to file, owner answers and queue gating. | TRUE |
| Print preview covers every form, including BIR Form 2307 | Merged `cf86c8c07` says every one of the 44 frozen BIR forms prints on the native canvas, including 2307. | TRUE |
| On Windows the preview follows edits live with a form guide and toolbar | `cf86c8c07` and `nsh/screens/print/PreviewWindow.tsx` implement the desktop preview, icon toolbar and Form guide. | TRUE for Windows |
| The What's New text makes no Buwiz confirmation-address or copy claim | The account-feed UI ships in 1.0.2 (merged A6 #1252) and the copy UI ships with A7 (#1266, merging next), but production `TIN_MAIL` rollout is server-controlled outside this repository: nothing of them shows until the account service turns them on, so the What's New text leaves them out. | TRUE for omission at the audit base |

## Forbidden/brand wording

- The listing uses “Buwiz Forms” as the app name and keeps `eBIRForms` only in the exact keyword line.
- The keyword line has exactly seven terms: `BIR, eBIRForms, Philippines, tax, returns, filing, 2551Q`.
- No reviewer note says “Unlock eBIRForms” or “Skip for now”.

## Reviewer notes

| Quoted text or behavior | Evidence | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” / “Continue with email” / “Enter your email” / “Check your email” | `nsh/screens/auth/signInCards.tsx` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx` | TRUE |
| “Set a PIN for this device” and “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Verify this TIN”, “Use my phone”, “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| Windows TIN verification uses no camera; it offers Choose files or the phone link | `nsh/screens/taxpayer/VerificationSection.tsx:192-197` takes the camera path only on iOS/Android and the desktop dialog offers the hand-off/Choose files. | TRUE |
| The practice account refuses papers and sharing | Practice verification writes are refused by `crates/bir-app-api/src/tax_profile_module.rs`; practice sharing/copy behavior is account-protocol enforcement. | TRUE for papers; PROTOCOL for sharing refusal |
| The exact practice verification refusal “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` | TRUE |
| The review account carries reserved test TIN rows marked “Test TIN”, and Queue practice uses one | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with one |
| After the practice refusal the return is a draft again with the server sentence | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. | TRUE for the app side |
| Queue starts the real filing path but practice is refused before sealing/sending | `crates/bir-core/src/background_cron.rs` and `crates/bir-core/src/relay.rs` | TRUE for the app side; PROTOCOL for production enforcement |
| Nothing from the practice account reaches the BIR | The refusal happens before seal/upload. | TRUE for the app side; PROTOCOL for production enforcement |
| Fixed review email/code | Partner Center/server provisioning. | OWNER |
| Certification/review notes are plain text and under 2,000 characters | `docs/stores/microsoft/review-notes.md` is paste-ready plain text and is guarded by `scripts/tests/test_store_texts.py`. | TRUE |

## Data-safety and age-rating consistency

- `docs/stores/microsoft/data-safety.md` already covers account/contact/profile data and the verification photos/documents. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- `docs/stores/microsoft/age-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN and registered name.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. Publishing the website policy page is an owner step.

## Remaining owner-only steps

Enter the app name, listing, exact keywords, reviewer notes, data-safety answers and age-rating answers in Partner Center against the exact 1.0.2 package, then publish them. This audit enters nothing and submits nothing.
