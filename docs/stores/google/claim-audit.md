# Claim audit for Google Play store text

Audit base: `origin/main` `be097c22` (`be097c2218de55c633c0d4df378b4a4b86a447c7`), with server behavior taken from the 1.0.2 relay/account protocol and PRs A1-A8/#1155. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Play Console or operations fact. No Play Console page was opened.

## Listing

The owner's Google Play scope is title and icon only. The short and full descriptions stay original; the 1.0.2 account-feature news is only in the What's New text. That is an owner scope decision, so the listing deliberately omits the sync/verification/sharing/confirmation claims audited below even where they are true.

| Claim | Evidence | Verdict |
|---|---|---|
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Short description exactly “Prepare, check, print and file Philippine BIR tax returns.” | `docs/stores/google/listing.md`; prepare/check/print/send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Android phones and tablets | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Android packaging is in `scripts/android_bundle.py` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Offline-first profiles, drafts, filings, settings and app lock in the app's own storage | Local profile/draft/settings rows are in `crates/bir-core`; the Android sandboxed app storage claim is platform behavior. | TRUE for local storage; OWNER for exact store wording |
| Preparing, checking and printing work without a connection after signing in | The print/check paths are local; the filing worker is the network path. | TRUE |
| Queue starts filing; editing/checking/printing alone sends nothing; Buwiz checks permission and the app seals the return for the filing service | `crates/bir-core/src/background_cron.rs` and `crates/bir-submit/src/client.rs`. | TRUE |
| Receipt tracking can read a user-chosen mailbox from the device with an app password | `crates/bir-core/src/email/fetcher.rs`. | TRUE |
| A device PIN protects the locked app | `nsh/screens/auth/LockPage.tsx` and the PIN code in `crates/bir-core`. | TRUE |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| Account tax profiles can appear on other devices after sign-in | Merged #1170 (`19eeef711`) reads the account's tax profiles after sign-in/app start/refresh and creates missing local branch profiles while keeping locally typed fields. | TRUE for account-row sync; the complete registration-details write-back is A8 protocol behavior and is deliberately not claimed |
| TIN verification in the app is optional and uses photos or PDF papers | Merged #1165 (`55ab75df7`) adds the optional verification section, uploads and retry behavior. | TRUE |
| Sharing can be view-only or prepare/file, and Ask to file is owner-decided | Merged #1254 (`3e56cdd9b`) implements Ask to file, owner answers and queue gating. | TRUE |
| Print preview covers every form, including BIR Form 2307 | Merged `cf86c8c07` says every one of the 44 frozen BIR forms prints, including 2307; Android presents the sheet through `nsh/src/print_android.rs`. | TRUE |
| The What's New text makes no Buwiz confirmation-address or copy claim | The account-feed UI ships in 1.0.2 (merged A6 #1252) and the copy UI ships with A7 (#1266, merging next), but production `TIN_MAIL` rollout is server-controlled outside this repository: nothing of them shows until the account service turns them on, so the What's New text leaves them out. | TRUE for omission at the audit base |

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
- `docs/stores/google/content-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN and registered name.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Buwiz confirmation retention and the optional copy. Publishing the website policy page is an owner step.

## Remaining owner-only steps

Enter the app name, listing, reviewer notes, Data safety answers and content-rating answers in Play Console against the exact 1.0.2 bundle, then publish them. This audit enters nothing and submits nothing.
