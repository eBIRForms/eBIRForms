# Claim audit for Google Play store text

Audit base: `origin/main` `44fa57fd7` (`44fa57fd71757dc24888b96656a3b06045492a86`), with server behavior taken from the relay/account protocol. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Play Console or operations fact. No Play Console page was opened.

## Listing

The full description opens with the disclaimer and ends with the BIR pages the forms, rules and deadlines come from. It keeps to preparing, checking, printing and filing. Of the account features it names only one, account sync: that profile details are also kept in the Buwiz account. It leaves out TIN verification, sharing, the Buwiz confirmation address and the copy of a confirmation.

| Claim | Evidence | Verdict |
|---|---|---|
| Disclaimer: an independent app, not a government app, representing neither the BIR nor any government entity | The owner's statement; `test_store_texts.py` holds the exact words. | OWNER |
| The four BIR pages under “Source of government information” | Each address answered on 23 December 2026. | TRUE; re-check before submission |
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Short description exactly “Prepare, check, print and file Philippine BIR tax returns.” | `docs/stores/google/listing.md`; prepare/check/print/send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Android phones and tablets | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Android packaging is in `scripts/android_bundle.py` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Offline-first profiles, drafts, filings, settings and app lock in the app's own storage | Local profile/draft/settings rows are in `crates/bir-core`; the Android sandboxed app storage claim is platform behavior. | TRUE for local storage; OWNER for exact store wording |
| The details of a taxpayer profile are also kept in the Buwiz account and come back on the person's other devices | `crates/bir-core/src/account_details_sync.rs`; `PRIVACY_POLICY.md` section 1, “Profile details synced to your account”. | TRUE for the app side; PROTOCOL for the account server |
| Preparing, checking and printing work without a connection after signing in | The print/check paths are local; the filing worker is the network path. | TRUE |
| Queue starts filing; editing, checking or printing alone sends no return; Buwiz checks permission and the app seals the return for the filing service | `crates/bir-core/src/background_cron.rs` and `crates/bir-submit/src/client.rs`. | TRUE |
| Buwiz gives the app its own signed record of the send. It is not a receipt from the BIR, which confirms by email | `verify_receipt` in `crates/bir-submit/src/trust.rs`; `PRIVACY_POLICY.md` section 3, steps 4 and 5. | TRUE |
| Receipt tracking can read a user-chosen mailbox from the device with an app password | `crates/bir-core/src/email/fetcher.rs`. | TRUE |
| A device PIN protects the locked app | `nsh/screens/auth/LockPage.tsx` and the PIN code in `crates/bir-core`. | TRUE |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| First version on Google Play | `com.buwiz.forms` is a new entry, and 1.0.3 is its first build. | OWNER |
| Prepares, checks and prints 44 BIR forms on a phone or tablet and files returns; BIR Form 2307 is a certificate to print | `docs/FORMS.md`; `certificate` in `nsh/screens/form/session.ts` (no queue or submit control for 2307). | TRUE |
| Print preview is drawn natively, with no embedded web view | `nsh/nsh.json` excludes `webview`; `crates/bir-sheet` draws every sheet and its PDF; `nsh/src/print_android.rs` shows it. | TRUE |
| Print opens Android's own print screen with the finished PDF; Save as PDF is one of its choices | `sheets/` holds 44 forms; `nsh/src/print_android.rs` hands the finished PDF to Android's print manager, whose own list has Save as PDF. The emulator recipe is `agent-recipes/e2e/android-native-print-suite.json`. | TRUE for the repository; re-check on the release artifact |
| Added rows and long texts print whole inside the form, and a full page goes on to a lettered page | `crates/bir-sheet/src/grow.rs` with `grow_tests.rs`; for long texts #1335, with `long_text_tests.rs` and `ops/whole_text_tests.rs`. | TRUE with #1335 |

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
| Independent app, not a government app; print preview shows the BIR's heading and seal because the page is the BIR's own form | The owner's statement, as in the listing; `sheets/` holds the BIR's forms as they are printed. | OWNER for the first part; TRUE for the second |
| “Verify this TIN” is Buwiz's own check, and the BIR has no part in it | `PRIVACY_POLICY.md` section 1, “The documents you send to verify a TIN”. | PROTOCOL |
| The review account's code stays the same and can be used again, also on another device | The account server. | PROTOCOL; try it on the final build before the notes are pasted (`README.md`, step 4) |
| “Open deletion page”, and the page asks for a code sent by email | `nsh/screens/settings/Buwiz.tsx`, whose hint says the same. | TRUE for the app side |
| The review account gets no email, so it cannot be deleted there | The account server. | PROTOCOL |
| Print preview opens Android's own print screen, with Save as PDF among its choices | `nsh/src/print_android.rs`; `fp-print` in `nsh/screens/form/FormPage.tsx` | TRUE |
| The privacy policy opens from Settings, General, Privacy policy | `nsh/screens/settings/General.tsx` | TRUE |
| “Set a PIN for this device” and “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Verify this TIN”, “Use my phone”, “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| The exact practice verification refusal “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` | TRUE |
| The review account carries reserved test TIN rows marked “Test TIN”, and Queue practice uses one | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with one |
| After the practice refusal the return is a draft again with the server sentence | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. | TRUE for the app side |
| Queue starts the real filing path but practice is refused before sealing/sending | `crates/bir-core/src/background_cron.rs` and `crates/bir-core/src/relay.rs` | TRUE for the app side; PROTOCOL for production enforcement |
| Nothing from the practice account reaches the BIR | The refusal happens before seal/upload. | TRUE for the app side; PROTOCOL for production enforcement |
| Fixed review email/code | Play Console/server provisioning. | OWNER |

## Data safety and content-rating consistency

- `docs/stores/google/data-safety.md` already covers account/contact/profile data and the verification photos/documents. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- The encryption answer in `data-safety.md` follows step 4 of the policy's section 3: No while that step names plain HTTP, Yes on the day it no longer does. `test_store_texts.py` holds the two together.
- `docs/stores/google/app-content.md` answers the other declarations. Government apps and financial features are the owner's statements.
- `docs/stores/google/content-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN and registered name.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. Publishing the website policy page is an owner step.

## Remaining owner-only steps

Create the app, then enter the app name, listing, reviewer notes, declarations, Data safety answers and content-rating answers in Play Console against the exact 1.0.3 bundle, then publish them. This audit enters nothing and submits nothing.
