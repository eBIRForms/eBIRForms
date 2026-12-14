# Claim audit for Apple store text and privacy answers

Audit base: `origin/main` `be097c22` (`be097c2218de55c633c0d4df378b4a4b86a447c7`), with the 1.0.2 account-protocol behavior taken from merged/in-review A1-A8 and the #1155 mail protocol. `TRUE` means directly backed by this repository at the audit base. `PROTOCOL` means the claim is a server behavior written in the relay/account protocol or its 1.0.2 implementation PRs and is not independently provable from the app repository alone. `OWNER` means the fact is a store-console or operations choice. No App Store Connect page was opened.

## Listing name, promotional text and description

| Claim | Evidence | Verdict |
|---|---|---|
| The app name is “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms` in `nsh/screens/auth/LockPage.tsx`. | TRUE |
| The keyword `eBIRForms` remains | Apple keywords in `docs/stores/apple/listing.md` include `eBIRForms`; the app description also says it covers the official eBIRForms package. | TRUE |
| “Prepare, validate, print and file Philippine BIR returns” on iPhone, iPad and Mac | Form data, validation, print and filing paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; iOS families and macOS/iOS packaging are in `nsh/nsh.json` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| The app covers the 43 forms of the official eBIRForms package | The form registry and form assets are under `forms/` and `crates/bir-core/src/forms/`; this is coverage of the package format, not a claim of affiliation. | TRUE |
| Drafts and returns stay on the device; filing starts only at Queue | Profiles/returns are local rows in `crates/bir-core/src/profile.rs` and the draft database; the send worker acts only after the queue transition in `crates/bir-core/src/background_cron.rs`, and the payload is sealed in `crates/bir-submit/src/client.rs`. | TRUE |
| Account sign-in uses an email code and no password | `crates/bir-core/src/email_sign_in.rs` starts and verifies six-digit email-code sign-in. | TRUE |
| Tax-profile registration details sync to the account and back on other devices | The app reads `GET /api/tax-profiles?include=all,details` and applies rows in `crates/bir-core/src/account_profile_sync.rs`; detail fields and versioned writes are the A8 account-protocol behavior. | TRUE for the read side in this repository; PROTOCOL for the complete encrypted server write/merge behavior |
| Synced detail fields are encrypted before storage, while registered/trade names are also held with the TIN verification record; secrets are not synced | The relay protocol encrypts the details object at rest as `tax-profile-details` with AES-256-GCM and keeps the two names on the TIN row. It refuses fields outside the explicit registration list, including PINs, authenticator secrets, keys and mailbox secrets. | PROTOCOL |
| Verification is optional for preparing; a TIN must be approved before filing | The verification section says a person can still prepare and print without verifying in `nsh/screens/taxpayer/VerificationSection.tsx`; send permission is TIN/account scoped in `crates/bir-submit/src/client.rs`. | TRUE |
| Verification photos/papers include a TIN ID, government ID, Form 2303 and a personal-TIN selfie | The paper kinds and picker/camera flow are in `nsh/screens/taxpayer/VerificationSection.tsx` and `crates/bir-submit/src/verification.rs`. | TRUE |
| Papers are uploaded only for review, encrypted before storage, and unsent drafts are deleted after 30 days | Upload is `crates/bir-submit/src/verification.rs`; encryption, staff review, draft status and the 30-day upkeep deletion are verification-server protocol behavior. | PROTOCOL |
| Sharing is owner-controlled by invite or approved Ask to file | Owner-facing Ask rows and the actions `Decline`, `Allow view` and `Allow filing` are in `nsh/screens/home/AccessRequests.tsx`; invite/ask/grant roles are the A4 sharing protocol. | TRUE for owner actions; PROTOCOL for invite storage and the complete grant lifecycle |
| View can prepare/print but not send; file can prepare and file while approved | Sharing roles are enforced through the account permission path; the UI exposes view/file outcomes in the shared TIN rows. | TRUE for the app-side permission outcome; PROTOCOL for server enforcement |
| The asker does not learn the owner's email; an invitee sees the inviter's email | The owner request row shows `requester_email`; the protocol says Ask answers never expose the owner account identity or email, and invites carry the inviter email plus only an HMAC/hint of the invitee address. | PROTOCOL |
| A verified TIN can use its Buwiz confirmation address | `TaxpayerProfile.confirmation_email` and form-writer resolution are in `crates/bir-core/src/profile.rs`; the address is carried into the return file name as the BIR requires. | TRUE for the app side; PROTOCOL for server assignment |
| BIR confirmations arrive at the Buwiz address and appear in the account feed, matched when their ticket is known | The A5/A6 confirmation-feed protocol defines the address, Gatekeeper checks and account feed. | PROTOCOL |
| The app downloads the confirmation email when opened | The feed-first/raw-on-open behavior is A6 protocol behavior. | PROTOCOL |
| The owner can turn on an optional copy to the owner's own email; the wait is 24 hours and off is immediate | The copy states, confirmation code, 24-hour delayed activation and immediate off transition are the #1155/A7 copy protocol. | PROTOCOL |
| Mailbox receipt tracking still reads a user-chosen mailbox from the device | Direct mailbox access is `crates/bir-core/src/email/fetcher.rs`; credentials are local profile data. | TRUE |
| No analytics, advertising, crash reporting or usage tracking | No analytics/ad/crash-reporting sender exists in the repository; logging is local in `crates/bir-core/src/log_files.rs`. | TRUE |
| Camera/photos are used only for chosen verification papers | iOS usage text is `nsh/nsh.json` `ios.infoPlist.NSCameraUsageDescription`; verification controls are in `nsh/screens/taxpayer/VerificationSection.tsx`; the manifest declares Photos or Videos and Other User Content. | TRUE |
| Promotional text length | The promotional text is exactly 170 characters, within the App Store Connect limit. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| “Buwiz Forms is the new name of eBIRForms” | `nsh/nsh.json` names the app and window `Buwiz Forms`; the listing keeps `eBIRForms` as the package/search keyword. | TRUE |
| Account tax profiles can appear on other devices after sign-in | Merged #1170 (`19eeef711`) reads the account's tax profiles after sign-in/app start/refresh and creates missing local branch profiles while keeping locally typed fields. | TRUE for account-row sync; the complete registration-details write-back is A8 protocol behavior and is deliberately not claimed |
| TIN verification in the app is optional and uses photos or PDF papers | Merged #1165 (`55ab75df7`) adds the optional verification section, uploads and retry behavior. | TRUE |
| Sharing can be view-only or prepare/file, and Ask to file is owner-decided | Merged #1254 (`3e56cdd9b`) implements Ask to file, owner answers and queue gating. | TRUE |
| Print preview covers every form, including BIR Form 2307 | Merged `cf86c8c07` says every one of the 44 frozen BIR forms prints on the native canvas, including 2307. | TRUE |
| On Mac the preview follows edits live with a form guide and toolbar | `cf86c8c07` and `nsh/screens/print/PreviewWindow.tsx` implement the desktop preview, icon toolbar and Form guide; the iOS text does not make this desktop-only claim. | TRUE for Mac |
| The What's New texts make no Buwiz confirmation-address or copy claim | A5's outbound `confirmation_email` support is present, but the account-feed and copy UI belong to open A6/A7 work and production `TIN_MAIL` rollout is server-controlled outside this repository. | TRUE for omission at the audit base |

## Removed or corrected brand/affiliation wording

- The listing uses the app name “Buwiz Forms” while retaining `eBIRForms` only as a keyword/package-coverage term.
- No reviewer note says “Unlock eBIRForms” or “Skip for now”.

## Reviewer notes: quoted screen text, word for word

| Quoted text | Exact source | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” | `nsh/screens/auth/signInCards.tsx` (`TAGLINE`) | TRUE |
| “Continue with email” | `nsh/screens/auth/signInCards.tsx` (`START_BUTTON`) | TRUE |
| “Enter your email” | `nsh/screens/auth/signInCards.tsx` (`EMAIL_TITLE`) | TRUE |
| “Check your email” | `nsh/screens/auth/signInCards.tsx` (`CODE_TITLE`) | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx` | TRUE |
| “Set a PIN for this device” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Verify this TIN” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “Use my phone” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` (`practice_verification_refusal`) | TRUE |

## Reviewer notes: practice-account behavior

| Claim | Evidence | Verdict |
|---|---|---|
| The review account carries reserved test TIN rows marked “Test TIN”, and Queue practice uses one | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with one |
| After the practice refusal the return is a draft again with the server sentence | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. | TRUE for the app side |
| Queue starts the real filing path but the practice account is refused before sealing or sending | Practice sends call `practice_send_refusal` from the real worker paths in `crates/bir-core/src/background_cron.rs`; `crates/bir-core/src/relay.rs` defines the pre-seal refusal. | TRUE for the app side |
| Nothing from the practice account reaches the BIR | The refusal precedes sealing/upload; regression coverage is in `crates/bir-core/src/background_cron.rs`. | TRUE for the app side; production server enforcement is PROTOCOL |
| Every verification write is refused for the practice account | `practice_verification_refusal` in `crates/bir-app-api/src/tax_profile_module.rs`; the server protocol makes adding papers, send-for-review and phone hand-off `403 account_practice`. | TRUE for the app-side refusal text; PROTOCOL for every server write |
| The fixed review email/code are the ones reviewers use | The fixed account/code are store-console and server provisioning facts. | OWNER |

## App Privacy, age rating and policy consistency

- `assets/ios/PrivacyInfo.xcprivacy` declares Photos or Videos and Other User Content for verification photos/papers, linked to the person, not tracking, purpose App Functionality. `scripts/ios_verification_permissions.py` and `scripts/tests/test_ios_verification_permissions.py` check the camera sentence, its absence from macOS, and those manifest entries.
- The age-rating sheet now answers user-generated content as limited account sharing: no public posts, no chat, but shared profile details can be visible to an invited/approved account.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, copies of shared profiles on other devices, practice accounts, Buwiz confirmation retention and the optional copy. The live website page remains an owner publishing step.

## Remaining owner-only steps

Enter the app name, listing text, reviewer notes, privacy-policy URL, age-rating answers and App Privacy answers in App Store Connect against the exact 1.0.2 artifact, then publish them. This audit enters nothing and submits nothing.
