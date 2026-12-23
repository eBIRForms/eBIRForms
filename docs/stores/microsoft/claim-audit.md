# Claim audit for Microsoft Store text

Audit base: `origin/main` `0ae09c840` (`0ae09c840154048c678e1446f41a3c38cf501ec3`), with server behavior taken from the relay/account protocol and PRs A1-A8/#1155. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Partner Center or operations fact. No Partner Center page was opened.

## Listing

| Claim | Evidence | Verdict |
|---|---|---|
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Search keywords exactly “BIR, eBIRForms, Philippines, tax, returns, filing, 2551Q” | `docs/stores/microsoft/listing.md` has exactly that keyword line. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Windows | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Windows packaging is in `scripts/package_nsh_windows.ps1` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. 39 can be filed from the app (`docs/FORMS.md`, Counts; `queue_submission` in `crates/bir-core/src/forms/support_level.rs`): 2200A, 2200AN, 2200M and 2200P cannot, and 2307 is only printed. | TRUE |
| Drafts/returns stay on the device and filing starts only at Queue | Local profile/draft rows are in `crates/bir-core`; the worker sends only after queueing and seals in `crates/bir-submit/src/client.rs`. | TRUE |
| Email-code sign-in, no password | `crates/bir-core/src/email_sign_in.rs`. | TRUE |
| Once a TIN is on the account, its registration details sync and come back on other devices | `crates/bir-core/src/account_profile_sync.rs` reads and applies account rows; `crates/bir-core/src/account_details_sync.rs` queues nothing for a TIN the account does not list; complete versioned details writes/merges are the A8 protocol. | TRUE for the read side; PROTOCOL for the complete encrypted sync |
| Synced detail fields are encrypted before storage, while registered/trade names are also held with the TIN verification record; PINs/keys/mailbox secrets are not synced | The account protocol encrypts the details object at rest as `tax-profile-details` and keeps the two names on the TIN row. It refuses fields outside the explicit registration list. | PROTOCOL |
| Verification is optional for preparing; a TIN must be approved before filing | `nsh/screens/taxpayer/VerificationSection.tsx` says verification can be skipped for prepare/print; `queueNow` in `nsh/screens/form/session.ts` stops Queue for a TIN that cannot send; the account server decides. | TRUE for the app side; PROTOCOL for the account server |
| Verification photos/papers can be picked or handed to a phone, including ID papers and a selfie | `nsh/screens/taxpayer/VerificationSection.tsx` and `crates/bir-submit/src/verification.rs`. | TRUE |
| Papers are encrypted for storage and deleted when the review or the later staff check ends; unsent drafts are deleted after 30 days | Verification-server protocol behavior. | PROTOCOL |
| Sharing is owner-controlled: the owner answers an Ask to file; view cannot send, file can send while approved | Owner actions are in `nsh/screens/home/AccessRequests.tsx`; ask/grant semantics are the A4 protocol. Neither the app nor the Buwiz account website offers an invitation, so no text names one. | TRUE for visible owner actions; PROTOCOL for full enforcement |
| Asking does not show the owner's email address | A4 sharing protocol. | PROTOCOL |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
| The listing makes no Buwiz confirmation-address, account-feed or confirmation-copy claim | Those parts are in the app but stay server-gated: production `TIN_MAIL` is controlled outside this repository, so nothing of them shows until the account service turns them on. The privacy policy keeps the conditional data-use text for when it does. | TRUE for omission at the audit base |
=======
| The listing makes no claim about Mail, the Buwiz confirmation address or the confirmation copy | Those parts are in the app and show only where the account service turns them on: first for the practice account that reviewers use, after the release for everybody. The listing and the What's New text name Mail then, in a change of their own. The reviewer notes, the data answers and the privacy policy name it from the start. | TRUE for omission |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| Outlook, Hotmail, Live and Microsoft 365 mailboxes cannot be used | `nsh/screens/taxpayer/mailProviders.ts` switches that provider off. | TRUE |
| Receipt tracking can still read a user-chosen mailbox from the device | `crates/bir-core/src/email/fetcher.rs`. | TRUE |
| Preparing, checking and printing work offline after signing in | Forms, checks and sheets are in the app (`crates/bir-core`, `crates/bir-sheet`); only the background worker, sign-in, sync and mail use the network. | TRUE |
| No analytics, advertising, crash reporting or usage tracking | No such sender exists in the repository; logging is local. | TRUE |
| Photos are used only for chosen verification papers | Windows verification uses file picking or the phone hand-off; verification controls are in `nsh/screens/taxpayer/VerificationSection.tsx`. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| Printing, print preview and Save as PDF are produced natively, with no embedded web view | `nsh/nsh.json` leaves `webview` out; `crates/bir-sheet` draws the forms; `nsh/src/print.rs` hands the finished PDF to the system. | TRUE |
| On Windows the preview follows edits live with a form guide and toolbar for all 44 forms, BIR Form 2307 included; Print opens the Windows print dialog, and Save as PDF writes the PDF | `nsh/screens/print/PreviewWindow.tsx`; `PrintDlgEx` in `nsh/src/print/windows.rs`; `sheets/` holds 44 forms. | TRUE for Windows |
| Added rows print inside their table, a long text prints whole in its own box, and a full page goes on to a lettered page (2-A, 2-B) | `crates/bir-sheet/src/grow.rs` with `grow_tests.rs`; for long texts `tall_rows.rs`, `long_text_tests.rs` and `ops/whole_text_tests.rs`. | TRUE |
| New return asks for the date, month or quarter on the forms that are named by one | `nsh/shell/NewReturn.tsx`; merged #1326. | TRUE |
| The registered name and address are one box each, and peso boxes show amounts the way the form files them | `crates/bir-app-api/src/screen_form_module.rs`; merged #1328 and #1337. | TRUE |
| The text names no account feature: no account sync, verification, sharing, Buwiz confirmation address or copy | The text itself; `test_store_texts.py` refuses “confirmation” and “copy” in it. | TRUE |

## Forbidden/brand wording

- The listing uses “Buwiz Forms” as the app name and keeps `eBIRForms` only in the exact keyword line.
- The keyword line has exactly seven terms: `BIR, eBIRForms, Philippines, tax, returns, filing, 2551Q`.
- No reviewer note says “Unlock eBIRForms” or “Skip for now”.

## Reviewer notes

| Quoted text or behavior | Evidence | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” / “Continue with email” / “Check your email” | `nsh/screens/auth/signInCards.tsx` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx` | TRUE |
| “Set a PIN for this device” and “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Unlock faster next time” with “Not now”, only where the device offers a face, a fingerprint or Windows Hello | `nsh/screens/auth/BiometricOffer.tsx` | TRUE |
| “New tax profile”, “Create taxpayer”, “Choose taxpayer type”, “New return”, “Open form”, “Check”, “No problems found.”, “Print preview”, “Queue”, “Queue this return?”, “Continue”, “Cancel queue” | `nsh/screens/taxpayer/NewTaxpayer.tsx`, `FormsTab.tsx` and `TaxpayerPage.tsx`; `nsh/shell/NewReturn.tsx`; `nsh/screens/form/FormPage.tsx` and `session.ts`. `test_store_texts.py` looks for every quoted text of the notes in the app. | TRUE |
| “Verify this TIN”, “Use my phone”, “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| Windows TIN verification uses no camera; it offers Choose files or the phone link | `pressTile` in `nsh/screens/taxpayer/VerificationSection.tsx` takes the camera path only on iOS/Android and the desktop dialog offers the hand-off/Choose files. | TRUE |
| The practice account refuses papers and sharing | Practice verification writes are refused by `crates/bir-app-api/src/tax_profile_module.rs`; practice sharing/copy behavior is account-protocol enforcement. | TRUE for papers; PROTOCOL for sharing refusal |
| The exact practice verification refusal “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` | TRUE |
| The review account carries the reserved test TIN 111-111-114 marked “Test TIN”, and Queue practice uses it | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with it and its details |
| After the practice refusal the return is a draft again, and the page shows the server's sentence without its code “(account_practice)” | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. `split_reason` in `crates/bir-app-api/src/send_state.rs` takes the code off. | TRUE for the app side |
| Queue starts the real filing path but practice is refused before sealing/sending | `crates/bir-core/src/background_cron.rs` and `crates/bir-core/src/relay.rs` | TRUE for the app side; PROTOCOL for production enforcement |
| Nothing from the practice account reaches the BIR | The refusal happens before seal/upload. | TRUE for the app side; PROTOCOL for production enforcement |
| The TIN 000-123-453 passes the check digit | `official_tin_check_code` in `crates/bir-core/src/validation.rs`; `test_store_texts.py` works it out. | TRUE |
| For a taxpayer that is not on the account Queue first asks for what is missing, then says “This TIN is not activated” | `queue` and `queueNow` in `nsh/screens/form/session.ts`; `nsh/screens/form/FormPage.tsx`. | TRUE |
| No sign-in email is sent for the review account, and its code can be used again | The account server. | PROTOCOL; try it on the final build before the notes are pasted |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
=======
| “Mail” shows the BIR's confirmation letters of a person's verified TINs, in the menu on the left | `nsh/screens/mail/`; `PRIVACY_POLICY.md` section 4 | TRUE for the app side; PROTOCOL for the account server |
| In the review account Mail holds three test letters, each marked “Test letter, not from the BIR” | The account server makes them for practice accounts; the page marks them (`letterWords` in `nsh/screens/mail/model.ts`). | PROTOCOL; look at them on the final build before the notes are pasted |
| Nobody can write, answer, send or delete in Mail | The page has no such button; the app's calls read letters and mark them as opened (`crates/bir-submit/src/confirmations.rs`). | TRUE |
| Only the review account has Mail until this version is in the store | The account server says for each account whether Mail is on; without that the app shows no Mail. | PROTOCOL; OWNER for the day it is turned on for everybody |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| Fixed review email/code | Partner Center/server provisioning. | OWNER |
| Certification/review notes are plain text and under 2,000 characters | `docs/stores/microsoft/review-notes.md` is paste-ready plain text and is guarded by `scripts/tests/test_store_texts.py`. | TRUE |

## Data-safety and age-rating consistency

<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
- `docs/stores/microsoft/data-safety.md` already covers account/contact/profile data and the verification photos/documents. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- `docs/stores/microsoft/age-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it, and a request shows the asker's email address to the owner.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. Publishing the website policy page is an owner step.
=======
- `docs/stores/microsoft/data-safety.md` covers account/contact/profile data, the verification photos/documents, the BIR's letters in Mail and which of them the person opened. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- `docs/stores/microsoft/age-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it, and the TIN's letters once the owner allows that, and a request shows the asker's email address to the owner.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Mail with the letters at the Buwiz confirmation address (what they hold, who reads them, for how long) and the optional copy. Publishing the website policy page is an owner step.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03

## Remaining owner-only steps

Enter the app name, listing, exact keywords, reviewer notes, data-safety answers and age-rating answers in Partner Center against the exact 1.0.3 package, then publish them. This audit enters nothing and submits nothing.
