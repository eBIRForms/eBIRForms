# Claim audit for Google Play store text

Audit base: `origin/main` `72f392e80` (`72f392e80a6a5ba6d2ad73db89ea623773566531`), with server behavior taken from the relay/account protocol. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Play Console or operations fact. No Play Console page was opened.

## Listing

The full description opens with the disclaimer and ends with the BIR pages the forms, rules and deadlines come from. It keeps to preparing, checking, printing and filing. Of the account features it names the sign-in and account sync: that a profile's registration details are also kept in the account once its TIN is on it. It says what filing needs: a TIN that Buwiz approved from papers, or one shared for filing. It leaves out how TIN verification and sharing work, the Buwiz confirmation address and the copy of a confirmation.

| Claim | Evidence | Verdict |
|---|---|---|
| Disclaimer: an independent app, not a government app, representing neither the BIR nor any government entity | The owner's statement; `test_store_texts.py` holds the exact words. | OWNER |
| The forms, rules and deadlines follow what the BIR publishes; the app works out the deadline dates itself; the four BIR pages to check them on | `crates/bir-core/src/calendar_rules.rs` and `official_holidays.rs` work the dates out in the app. Each address answered on 23 December 2026, and the Tax Code page showed the code. | TRUE; re-check the pages before submission |
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Short description exactly “Prepare, check, print and file Philippine BIR tax returns.” | `docs/stores/google/listing.md`; prepare/check/print/send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Android phones and tablets | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Android packaging is in `scripts/android_bundle.py` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| A Buwiz account is needed: an email address and a 6-digit code | `nsh/screens/auth/Gate.tsx` (the whole window until the device is signed in); `crates/bir-core/src/email_sign_in.rs`; `PRIVACY_POLICY.md`, “In short”. | TRUE |
| Profiles, drafts, filings, settings and app lock in the app's own storage | Local profile/draft/settings rows are in `crates/bir-core`; the Android sandboxed app storage claim is platform behavior. | TRUE |
| Once a TIN is on the Buwiz account, the profile's registration details are also kept there and come back on the person's other devices; drafts and filed returns do not | `crates/bir-core/src/account_details_sync.rs` (a profile the account does not list stays on the device); `PRIVACY_POLICY.md` section 1, “Profile details synced to your account”. | TRUE for the app side; PROTOCOL for the account server |
| Preparing, checking and printing work without a connection after signing in | The print/check paths are local; the filing worker is the network path. | TRUE |
| Queue starts filing; editing, checking or printing alone sends no return | `crates/bir-core/src/background_cron.rs` and `crates/bir-submit/src/client.rs`. | TRUE |
| A TIN must be approved on the account, or shared for filing, before a return can be filed; the papers for a personal and a business TIN; it is Buwiz's own check | `nsh/screens/taxpayer/VerificationSection.tsx`; `PRIVACY_POLICY.md` section 1, “The TINs on your account” and “The documents you send to verify a TIN”. | TRUE for the app side; PROTOCOL for the account server |
| Keep the app open until the return shows as Submitted | `crates/bir-core/src/send_in_flight.rs` and `nsh/src/phone_android.rs`: the send runs in the open app. “Submitted” is the status in `nsh/screens/filings/model.ts`. | TRUE |
| The app encrypts the return for the filing service, which opens it in memory, sends it to the BIR and keeps no contents after the send | `crates/bir-submit/src/seal.rs`; `PRIVACY_POLICY.md`, “In short” and section 3, steps 2 and 3. | TRUE for the app side; PROTOCOL for the service |
| Buwiz gives the app its own signed record of the send. It is not a receipt from the BIR, which confirms by email to the address on the return | `verify_receipt` in `crates/bir-submit/src/trust.rs`; `PRIVACY_POLICY.md` section 3, steps 4 and 5. | TRUE |
| Receipt tracking reads the person's mailbox from the device with an app password, while the app is open; Outlook, Hotmail, Live and Microsoft 365 cannot be used | `crates/bir-core/src/email/fetcher.rs`; `nsh/screens/taxpayer/mailProviders.ts`; `nsh/screens/taxpayer/Inbox.tsx`; `PRIVACY_POLICY.md` section 5. | TRUE |
| The app has its own lock, a 4-digit PIN set on each device | `nsh/screens/auth/SetPinPage.tsx`, `nsh/screens/auth/LockPage.tsx` and the PIN code in `crates/bir-core`. | TRUE |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. | TRUE |
| 39 of the forms can be filed from the app; 2200A, 2200AN, 2200M and 2200P can be prepared and printed only; 2307 is a certificate to print | `docs/FORMS.md`, Counts and the Queue column; `queue_submission` in `crates/bir-core/src/forms/support_level.rs`; `NEVER_FILED_REASON` in `crates/bir-core/src/forms/form_2307.rs`. `test_store_texts.py` holds the texts to `docs/FORMS.md`. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| Prepares, checks and prints 44 BIR forms on a phone or tablet and files 39 of them; the four forms that are not filed; BIR Form 2307 is a certificate to print | As in the listing, and `certificate` in `nsh/screens/form/session.ts` (no queue or submit control for 2307). | TRUE |
| Print preview opens Android's own print screen with the finished PDF; Save as PDF is one of its choices | `sheets/` holds 44 forms; `nsh/src/print_android.rs` hands the finished PDF to Android's print manager, whose own list has Save as PDF. The emulator recipe is `agent-recipes/e2e/android-native-print-suite.json`. | TRUE for the repository; re-check on the release artifact |
| Added rows and long texts print in full inside the form, and a full page goes on to page 2-A, 2-B and so on | `crates/bir-sheet/src/grow.rs` with `grow_tests.rs`; for long texts `tall_rows.rs`, `long_text_tests.rs` and `ops/whole_text_tests.rs`. | TRUE |

The What's New text names no account feature: no sync, verification, sharing, Buwiz confirmation address or copy.

## Forbidden/brand wording

- The listing uses “Buwiz Forms” as the app name and names no government program or package.
- No Google text says that Buwiz Forms had another name, and no reviewer note says “Skip for now”.
- On Android the app says what the BIR's old program is, without its name: in Settings and Filings (`nsh/lib/oldProgram.ts`) and in the forms' notes (`override_texts` in `screen_form_module.rs`). Its log files and their lines carry the app's name (`log_files.rs`, `written_line` in `logging.rs`).
- Two things of the BIR's own keep the name there: its sender address `ebirforms-noreply@bir.gov.ph` in the line about the inbox (`trackingLine` in `nsh/screens/taxpayer/logic.ts`), because a person searches for exactly that address, and the BIR's letters, which the app shows as they came.

## Reviewer notes

| Quoted text or behavior | Evidence | Verdict |
|---|---|---|
| “Prepare, file and print your BIR returns.” / “Continue with email” / “Enter your email” / “Check your email” | `nsh/screens/auth/signInCards.tsx` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx` | TRUE |
| Independent app, not a government app; the BIR's heading and seal appear only on the tax form itself, which the app draws and fills in | The owner's statement, as in the listing; `sheets/` holds the BIR's forms as they are printed, and `crates/bir-sheet` draws them. | OWNER for the first part; TRUE for the second |
| The order after the code: “Set a PIN for this device”, “Who will use Buwiz Forms on this device?”, “New tax profile” | `nsh/screens/auth/Locked.tsx`, `Setup.tsx` and `chooseSolo` in `state.ts`. | TRUE; walk through it on the final build |
| The TIN 000-123-453 passes the check digit | `official_tin_check_code` in `crates/bir-core/src/validation.rs`; `test_store_texts.py` works it out. | TRUE |
| “Create taxpayer”, “Create and verify”, “Choose forms”, “Save forms”, “New return”, “Open form”, “Check”, “Queue”, “Cancel queue” | `nsh/screens/taxpayer/NewTaxpayer.tsx`, `FormsTab.tsx` and `TaxpayerPage.tsx`; `nsh/shell/NewReturn.tsx`; `nsh/screens/form/FormPage.tsx`. | TRUE |
| “Verify this TIN” is Buwiz's own check, and the BIR has no part in it | `PRIVACY_POLICY.md` section 1, “The documents you send to verify a TIN”. | PROTOCOL |
| The review account's code stays the same and can be used again, also on another device, and no email is sent at sign-in | The account server. | PROTOCOL; try it on the final build before the notes are pasted (`README.md`, step 4) |
| “Open deletion page”, and the page asks for a code sent by email | `nsh/screens/settings/Buwiz.tsx`, whose hint says the same. | TRUE for the app side |
| The deletion page sends a new code to the account's address, and the review account's mailbox is not shared | The account server; who can read the mailbox is the owner's fact. | PROTOCOL; OWNER for the mailbox |
| Print preview opens Android's own print screen, with Save as PDF among its choices | `nsh/src/print_android.rs`; `fp-print` in `nsh/screens/form/FormPage.tsx` | TRUE |
| The privacy policy opens from Settings, General, Privacy policy | `nsh/screens/settings/General.tsx` | TRUE |
| “Set a PIN for this device” and “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Verify this TIN” is a part of New tax profile; a paper opens the camera, or the picker without one | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| On the practice account no paper leaves the phone: “Couldn't send for review. Try again” with “This is a practice account: Buwiz never reviews its papers.” | `practice_verification_refusal` in `crates/bir-app-api/src/tax_profile_module.rs`; `nsh/screens/taxpayer/VerificationStatus.tsx` | TRUE |
| “This TIN is not activated” for a taxpayer that is not on the account | `queueNow` in `nsh/screens/form/session.ts`; `nsh/screens/form/FormPage.tsx` | TRUE |
| The review account carries the reserved test TIN 111-111-114, marked “Test TIN”, and Queue practice uses it | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with 111-111-114 and its details |
| After the practice refusal the return is a draft again with the server sentence | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. | TRUE for the app side |
| Queue starts the real filing path but practice is refused before sealing/sending | `crates/bir-core/src/background_cron.rs` and `crates/bir-core/src/relay.rs` | TRUE for the app side; PROTOCOL for production enforcement |
| Nothing from the practice account reaches the BIR | The refusal happens before seal/upload. | TRUE for the app side; PROTOCOL for production enforcement |
| Fixed review email/code | Play Console/server provisioning. | OWNER |

## Data safety and content-rating consistency

- `docs/stores/google/data-safety.md` already covers account/contact/profile data and the verification photos/documents. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- The encryption answer in `data-safety.md` follows step 4 of the policy's section 3: No while that step names plain HTTP, Yes on the day it no longer does. `test_store_texts.py` holds the two together.
- `docs/stores/google/app-content.md` answers the other declarations. Government apps and financial features are the owner's statements.
- `docs/stores/google/content-rating.md` answers user-generated content as limited account sharing: no public posts or chat; a live share shows the TIN and registered name, and a request or an invitation an email address.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. Publishing the website policy page is an owner step.

## Remaining owner-only steps

Create the app, then enter the app name, listing, reviewer notes, declarations, Data safety answers and content-rating answers in Play Console against the exact 1.0.3 bundle, then publish them. This audit enters nothing and submits nothing.
