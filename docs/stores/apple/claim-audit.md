# Claim audit for Apple store text and privacy answers

Audit base: `origin/main` `0ae09c840` (`0ae09c840154048c678e1446f41a3c38cf501ec3`), with the account behavior taken from the account protocol (A1-A8) and the #1155 mail protocol. `TRUE` means directly backed by this repository at the audit base. `PROTOCOL` means the claim is a server behavior written in the relay/account protocol or its implementation PRs and is not independently provable from the app repository alone. `OWNER` means the fact is a store-console or operations choice. No App Store Connect page was opened.

## Listing name, promotional text and description

| Claim | Evidence | Verdict |
|---|---|---|
| The app name is “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms` in `nsh/screens/auth/LockPage.tsx`. | TRUE |
| The keyword `eBIRForms` remains | Apple keywords in `docs/stores/apple/listing.md` include `eBIRForms`. | TRUE |
| “Prepare, validate, print and file Philippine BIR returns” on iPhone, iPad and Mac | Form data, validation, print and filing paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; iOS families and macOS/iOS packaging are in `nsh/nsh.json` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. 39 can be filed from the app (`docs/FORMS.md`, Counts; `queue_submission` in `crates/bir-core/src/forms/support_level.rs`): 2200A, 2200AN, 2200M and 2200P cannot, and 2307 is only printed. | TRUE |
| Drafts and returns stay on the device; filing starts only at Queue | Profiles/returns are local rows in `crates/bir-core/src/profile.rs` and the draft database; the send worker acts only after the queue transition in `crates/bir-core/src/background_cron.rs`, and the payload is sealed in `crates/bir-submit/src/client.rs`. | TRUE |
| Account sign-in uses an email code and no password | `crates/bir-core/src/email_sign_in.rs` starts and verifies six-digit email-code sign-in. | TRUE |
| Once a TIN is on the account, its registration details sync to the account and back on other devices | The app reads `GET /api/tax-profiles?include=all,details` and applies rows in `crates/bir-core/src/account_profile_sync.rs`; `crates/bir-core/src/account_details_sync.rs` queues nothing for a TIN the account does not list; detail fields and versioned writes are the A8 account-protocol behavior. | TRUE for the read side in this repository; PROTOCOL for the complete encrypted server write/merge behavior |
| Synced detail fields are encrypted before storage, while registered/trade names are also held with the TIN verification record; secrets are not synced | The relay protocol encrypts the details object at rest as `tax-profile-details` with AES-256-GCM and keeps the two names on the TIN row. It refuses fields outside the explicit registration list, including PINs, authenticator secrets, keys and mailbox secrets. | PROTOCOL |
| Verification is optional for preparing; a TIN must be approved before filing | The verification section says a person can still prepare and print without verifying in `nsh/screens/taxpayer/VerificationSection.tsx`; `queueNow` in `nsh/screens/form/session.ts` stops Queue for a TIN that cannot send; the account server decides. | TRUE for the app side; PROTOCOL for the account server |
| On iPhone and iPad a paper is photographed (the picker opens without a camera); on Mac a paper tile offers “Use my phone” and “Choose files” | `pressTile` and `takeCamera` in `nsh/screens/taxpayer/VerificationSection.tsx`. | TRUE |
| Verification photos/papers include a TIN ID, government ID, Form 2303 and a personal-TIN selfie | The paper kinds and picker/camera flow are in `nsh/screens/taxpayer/VerificationSection.tsx` and `crates/bir-submit/src/verification.rs`. | TRUE |
| Papers are uploaded only for review, encrypted before storage, and deleted when the review or the later staff check ends; unsent drafts are deleted after 30 days | Upload is `crates/bir-submit/src/verification.rs`; encryption, staff review, draft status and the 30-day upkeep deletion are verification-server protocol behavior. | PROTOCOL |
| Sharing is owner-controlled: the owner answers an Ask to file | Owner-facing Ask rows and the actions `Decline`, `Allow view` and `Allow filing` are in `nsh/screens/home/AccessRequests.tsx`; ask/grant roles are the A4 sharing protocol. Neither the app nor the Buwiz account website offers an invitation, so no text names one. | TRUE for owner actions; PROTOCOL for the complete grant lifecycle |
| View can prepare/print but not send; file can prepare and file while approved | Sharing roles are enforced through the account permission path; the UI exposes view/file outcomes in the shared TIN rows. | TRUE for the app-side permission outcome; PROTOCOL for server enforcement |
| Asking does not show the owner's email address | The owner request row shows `requester_email`; the protocol says Ask answers never expose the owner account identity or email. | PROTOCOL |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
| The listing makes no Buwiz confirmation-address, account-feed or confirmation-copy claim | Those parts are in the app but stay server-gated: production `TIN_MAIL` is controlled outside this repository, so nothing of them shows until the account service turns them on. The privacy policy keeps the conditional data-use text for when it does. | TRUE for omission at the audit base |
=======
| The listing makes no claim about Mail, the Buwiz confirmation address or the confirmation copy | Those parts are in the app and show only where the account service turns them on: first for the practice account that reviewers use, after the release for everybody. The listing and the What's New text name Mail then, in a change of their own. The reviewer notes, the data answers and the privacy policy name it from the start. | TRUE for omission |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| Outlook, Hotmail, Live and Microsoft 365 mailboxes cannot be used | `nsh/screens/taxpayer/mailProviders.ts` switches that provider off. | TRUE |
| Mailbox receipt tracking still reads a user-chosen mailbox from the device | Direct mailbox access is `crates/bir-core/src/email/fetcher.rs`; credentials are local profile data. | TRUE |
| Preparing, checking and printing work offline after signing in | Forms, checks and sheets are in the app (`crates/bir-core`, `crates/bir-sheet`); only the background worker, sign-in, sync and mail use the network. | TRUE |
| No analytics, advertising, crash reporting or usage tracking | No analytics/ad/crash-reporting sender exists in the repository; logging is local in `crates/bir-core/src/log_files.rs`. | TRUE |
| Camera/photos are used only for chosen verification papers | iOS usage text is `nsh/nsh.json` `ios.infoPlist.NSCameraUsageDescription`; verification controls are in `nsh/screens/taxpayer/VerificationSection.tsx`; the manifest declares Photos or Videos and Other User Content. | TRUE |
| Promotional text length | The promotional text is 128 characters, within App Store Connect's 170-character limit. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| Printing, print preview and Save as PDF are produced natively, with no embedded web view | `nsh/nsh.json` leaves `webview` out; `crates/bir-sheet` draws the forms; `nsh/src/print.rs` hands the finished PDF to the system. | TRUE |
| On iPhone and iPad Print opens the system's print sheet with the final PDF for all 44 forms, BIR Form 2307 included, and Save as PDF is done there | `nsh/src/print.rs` and `nsh/src/print/native_sheet.rs` (`UIPrintInteractionController`); `sheets/` holds 44 forms. | TRUE |
| On Mac the preview follows edits live with a form guide and toolbar; Print opens the macOS print dialog, and Save as PDF writes the PDF | `nsh/screens/print/PreviewWindow.tsx`; `NSPrintOperation` in `nsh/src/print.rs`. The iOS text does not make this claim. | TRUE for Mac |
| Added rows print inside their table, a long text prints whole in its own box, and a full page goes on to a lettered page (2-A, 2-B) | `crates/bir-sheet/src/grow.rs` with `grow_tests.rs`; for long texts `tall_rows.rs`, `long_text_tests.rs` and `ops/whole_text_tests.rs`. | TRUE |
| New return asks for the date, month or quarter on the forms that are named by one | `nsh/shell/NewReturn.tsx`; merged #1326. | TRUE |
| The registered name and address are one box each, and peso boxes show amounts the way the form files them | `crates/bir-app-api/src/screen_form_module.rs`; merged #1328 and #1337. | TRUE |
| The texts name no account feature: no account sync, verification, sharing, Buwiz confirmation address or copy | The texts themselves; `test_store_texts.py` refuses “confirmation” and “copy” in them. | TRUE |

## Removed or corrected brand/affiliation wording

- The listing uses the app name “Buwiz Forms” while retaining `eBIRForms` only as a keyword.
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
| “Unlock faster next time” with “Not now”, only where the device offers a face, a fingerprint or Windows Hello | `nsh/screens/auth/BiometricOffer.tsx` | TRUE |
| “New tax profile”, “Create taxpayer”, “Choose taxpayer type”, “Choose forms”, “Save forms”, “New return”, “Open form”, “Check”, “No problems found.”, “Print preview”, “Queue”, “Queue this return?”, “Continue”, “Cancel queue” | `nsh/screens/taxpayer/NewTaxpayer.tsx`, `FormsTab.tsx` and `TaxpayerPage.tsx`; `nsh/shell/NewReturn.tsx`; `nsh/screens/form/FormPage.tsx` and `session.ts`. `test_store_texts.py` looks for every quoted text of the notes in the app. | TRUE |
| “Verify this TIN” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “Create and verify”, the button once every required paper is added | `nsh/screens/taxpayer/NewTaxpayer.tsx` | TRUE |
| “Use my phone” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` (`practice_verification_refusal`) | TRUE |

## Reviewer notes: practice-account behavior

| Claim | Evidence | Verdict |
|---|---|---|
| The review account carries the reserved test TIN 111-111-114 marked “Test TIN”, and Queue practice uses it | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with it and its details |
| After the practice refusal the return is a draft again, and the page shows the server's sentence without its code “(account_practice)” | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. `split_reason` in `crates/bir-app-api/src/send_state.rs` takes the code off. | TRUE for the app side |
| Queue starts the real filing path but the practice account is refused before sealing or sending | Practice sends call `practice_send_refusal` from the real worker paths in `crates/bir-core/src/background_cron.rs`; `crates/bir-core/src/relay.rs` defines the pre-seal refusal. | TRUE for the app side |
| Nothing from the practice account reaches the BIR | The refusal precedes sealing/upload; regression coverage is in `crates/bir-core/src/background_cron.rs`. | TRUE for the app side; production server enforcement is PROTOCOL |
| On the practice account “Create and verify” and “Use my phone” are refused; a paper added before that stays on the device | `create_verify_tin` and `create_verification_handoff` with `practice_verification_refusal` in `crates/bir-app-api/src/tax_profile_module.rs`; `acceptFile` in `nsh/screens/taxpayer/VerificationSection.tsx` only keeps the paper; the server protocol makes adding papers, send-for-review and phone hand-off `403 account_practice`. | TRUE for the app-side refusal text; PROTOCOL for every server write |
| The TIN 000-123-453 passes the check digit | `official_tin_check_code` in `crates/bir-core/src/validation.rs`; `test_store_texts.py` works it out. | TRUE |
| For a taxpayer that is not on the account Queue first asks for what is missing, then says “This TIN is not activated” | `queue` and `queueNow` in `nsh/screens/form/session.ts`; `nsh/screens/form/FormPage.tsx`. | TRUE |
| No sign-in email is sent for the review account, and its code can be used again | The account server. | PROTOCOL; try it on the final build before the notes are pasted |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
=======
| “Mail” shows the BIR's confirmation letters of a person's verified TINs, as the last button at the bottom of the screen on iPhone and iPad and in the menu on the left on Mac | `nsh/screens/mail/`; `PRIVACY_POLICY.md` section 4 | TRUE for the app side; PROTOCOL for the account server |
| In the review account Mail holds three test letters, each marked “Test letter, not from the BIR” | The account server makes them for practice accounts; the page marks them (`letterWords` in `nsh/screens/mail/model.ts`). | PROTOCOL; look at them on the final build before the notes are pasted |
| Nobody can write, answer, send or delete in Mail | The page has no such button; the app's calls read letters and mark them as opened (`crates/bir-submit/src/confirmations.rs`). | TRUE |
| Only the review account has Mail until this version is in the store | The account server says for each account whether Mail is on; without that the app shows no Mail. | PROTOCOL; OWNER for the day it is turned on for everybody |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| The fixed review email/code are the ones reviewers use | The fixed account/code are store-console and server provisioning facts. | OWNER |

## App Privacy, age rating and policy consistency

<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
- `assets/ios/PrivacyInfo.xcprivacy` declares Photos or Videos and Other User Content for verification photos/papers, linked to the person, not tracking, purpose App Functionality. `scripts/ios_verification_permissions.py` and `scripts/tests/test_ios_verification_permissions.py` check the camera sentence, its absence from macOS, and those manifest entries.
- The age-rating sheet now answers user-generated content as limited account sharing: no public posts, no chat, but the shared TIN, its registered name and the profile details synced for it can be visible to an approved account, and a request shows the asker's email address to the owner.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. The live website page remains an owner publishing step.
=======
- `assets/ios/PrivacyInfo.xcprivacy` declares Photos or Videos and Other User Content for verification photos/papers, linked to the person, not tracking, purpose App Functionality, and in the same way Emails or Text Messages and Product Interaction for Mail. `scripts/ios_verification_permissions.py` and `scripts/tests/test_ios_verification_permissions.py` check the camera sentence, its absence from macOS, and those manifest entries.
- The age-rating sheet now answers user-generated content as limited account sharing: no public posts, no chat, but the shared TIN, its registered name and the profile details synced for it, and the TIN's letters once the owner allows that, can be visible to an approved account, and a request shows the asker's email address to the owner.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Mail with the letters at the Buwiz confirmation address (what they hold, who reads them, for how long) and the optional copy. The live website page remains an owner publishing step.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03

## Remaining owner-only steps

Enter the app name, listing text, reviewer notes, privacy-policy URL, age-rating answers and App Privacy answers in App Store Connect against the exact 1.0.3 artifact, then publish them. This audit enters nothing and submits nothing.
