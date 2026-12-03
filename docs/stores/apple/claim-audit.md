# Claim audit for Apple store text

Audit base: `origin/main` `7b426ced` (the branch point). `TRUE` means the claim is directly backed at that commit. `FALSE` means main currently contradicts it. `UNPROVEN` means the exact 1.0.0 build does not exist yet, so the owner must re-check at the tag even when the current code supports the claim.

## Listing description and promotional text

| Claim | Verdict | Evidence / corrected wording |
|---|---|---|
| “Prepare, validate, print and file Philippine BIR returns.” | UNPROVEN for 1.0.0; supported at main | 43 forms/validation/XML/queue are shared at `docs/FEATURES.md:72`; print preview is listed at `docs/FEATURES.md:23`; release filing routes to Buwiz at `crates/bir-core/src/transport.rs:671-680`. Correct only if the v1.0.0 release build still has these. |
| “on iPhone, iPad and Mac” | TRUE | iOS `UIDeviceFamily` includes iPhone and iPad at `nsh/nsh.json:26-33`; macOS packaging/platform support is documented at `docs/platforms/macos.md`; iOS platform page at `docs/platforms/ios.md`. |
| “taxpayer profiles, drafts, filings, settings and the app lock are stored in the app's own storage on your device” | TRUE | What is stored on device is listed at `PRIVACY_POLICY.md:63-82`; macOS data path is `crates/bir-core/src/platform/macos.rs:23-35`; iOS app storage path is `crates/bir-core/src/platform/ios.rs:6-18`. |
| “prepare, check and print a return without a connection after signing in” | TRUE | `PRIVACY_POLICY.md:54-58` says preparing, checking and printing work without the server once signed in. |
| “Nothing is sent merely by editing, checking or printing: filing starts only when you press Queue.” | TRUE | `PRIVACY_POLICY.md:100-103` says nothing is sent until Queue; `PRIVACY_POLICY.md:16` says a return is sent only when Queue is pressed. |
| “Queue files it through Buwiz” | TRUE for a real account in a release build | Release builds file through Buwiz at `crates/bir-core/src/transport.rs:671-680`; `sends_through_buwiz` is `crates/bir-core/src/transport.rs:697-700`. |
| “Buwiz checks permission for the account and TIN, seals the return for its filing service, and returns a signed receipt” | TRUE | The permission request, sealing and receipt flow is `PRIVACY_POLICY.md:105-123`. |
| “Receipt tracking is optional … reads the mailbox you choose for BIR confirmation mail” | TRUE | Receipt tracking is optional and reads BIR confirmation mail at `PRIVACY_POLICY.md:145-154`; the screen switch is `nsh/screens/taxpayer/Inbox.tsx:203-206`. |
| “connection uses an app password from your mail provider” | TRUE | Provider app-password instructions are `nsh/screens/taxpayer/mailProviders.ts:18-60`; the phone screen says the inbox is checked with an app password at `nsh/screens/taxpayer/Inbox.tsx:208-211`. |
| “the mailbox is read from your device, not through Buwiz” | TRUE | `PRIVACY_POLICY.md:160-162` says the mailbox is read from the device and nothing from it is sent to Goldcoders. |
| “A device PIN protects the app when it is locked.” | TRUE | Lock page heading and PIN cells are `nsh/screens/auth/LockPage.tsx:75-90`; Set PIN is `nsh/screens/auth/SetPinPage.tsx:39-56`. |
| “Face ID or Touch ID can unlock it where you turn that on, and the PIN remains available as the fallback.” | TRUE | Labels are `nsh/screens/auth/LockPage.tsx:8-12`; the biometric button is `nsh/screens/auth/LockPage.tsx:91-93`; the fallback sentence is `nsh/screens/settings/Security.tsx:60`. |
| “covers the 43 forms of the official eBIRForms package” | TRUE | `docs/FEATURES.md:72` names the 43 forms; `README.md:24-27` also says 43 forms, but README's Queue paragraph is stale and was not used. |
| “validation, frozen print sheets, draft amendments, filing status, and a calendar of deadlines” | TRUE | Shared statuses/forms are `docs/FEATURES.md:72-75`; frozen sheets are `docs/FEATURES.md:80`. |
| Privacy policy URL | TRUE | The public URL is recorded at `docs/platforms/android.md:164`; the policy file is `PRIVACY_POLICY.md`. |
| Keywords list | UNPROVEN | Keywords are editorial metadata, not behavior; they do not claim sending is simulated. |

## Reviewer notes

| Claim / quoted screen text | Verdict | Evidence / corrected wording |
|---|---|---|
| “Continue with email” | TRUE word for word | `nsh/screens/auth/signInCards.tsx:16-18`. |
| “Enter your email” | TRUE word for word | `nsh/screens/auth/signInCards.tsx:19-22`. |
| “Check your email” | TRUE word for word | `nsh/screens/auth/signInCards.tsx:23-24`. |
| “Set a PIN for this device” | TRUE word for word | `nsh/screens/auth/SetPinPage.tsx:39-42`. |
| “Done” | TRUE word for word | `nsh/screens/auth/SetPinPage.tsx:54-56`. |
| “Unlock eBIRForms” | TRUE word for word | `nsh/screens/auth/LockPage.tsx:75-78`. |
| “Forgot PIN?” | TRUE word for word | `nsh/screens/auth/LockPage.tsx:98-101`. |
| “Not you? Sign out” | TRUE word for word | `nsh/screens/auth/LockPage.tsx:103`. |
| “Just me or my business” | TRUE word for word | `nsh/screens/auth/Setup.tsx:41-47`. |
| “Prepare, file and print your BIR returns.” | TRUE word for word | `nsh/screens/auth/signInCards.tsx:16-18`. |
| Sign-in uses email plus a six-digit code | TRUE | The gate flow is email then code at `nsh/screens/auth/Gate.tsx:1-5`; the email sentence says a 6-digit code at `nsh/screens/auth/signInCards.tsx:20-22`. |
| The review code is only in App Store Connect fields, not the file | TRUE | `review-notes.md` contains no address, code, password or PIN value. |
| Set PIN is part of first sign-in | TRUE | The first-run PIN page is `nsh/screens/auth/SetPinPage.tsx:39-56`. |
| Queue is the real filing action | TRUE for real accounts in release builds | Release filing is `crates/bir-core/src/transport.rs:671-680`; Queue starts a send only when pressed (`PRIVACY_POLICY.md:100-103`). |
| “For the review account, the Buwiz server is expected to refuse permission before any real return is filed.” | FALSE at main | Main instead marks the practice/review account as a client-side dry run at `crates/bir-core/src/transport.rs:474-484` and prevents even the relay route at `crates/bir-core/src/transport.rs:657-660`. Corrected wording is present in `review-notes.md`, but it is valid only after the server-refusal behavior lands. |
| “That refusal … protecting the review account from filing anything real” | FALSE at main in this exact mechanism | The protection exists, but it is client-side dry-run, not a server refusal (`crates/bir-core/src/transport.rs:632-633`, `crates/bir-core/src/transport.rs:657-663`). Do not paste until fixed. |
| Nothing says the app only simulates sending | TRUE in the final reviewer text | `review-notes.md` deliberately avoids that claim. The current code/privacy policy do use simulation language for practice accounts (`PRIVACY_POLICY.md:60-62`, `PRIVACY_POLICY.md:142-143`), so the behavior/policy mismatch must be resolved before 1.0.0. |
| Invented review values, no real TIN or taxpayer identity | TRUE as instruction | This is review procedure, not app behavior. |

## App Privacy answers

| Answer | Verdict | Evidence / corrected wording |
|---|---|---|
| No tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:30-33`; each type's tracking flag is false in the nine dictionaries at lines 36-143. |
| Name — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:96-107`. |
| Email Address — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:36-47`. |
| Phone Number — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:120-131`. |
| Physical Address — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:108-119`. |
| Other Financial Info — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:60-71`. |
| User ID — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:48-59`. |
| Device ID — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:72-83`. |
| Other Diagnostic Data — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:84-95`. |
| Other Data Types: date of birth — App Functionality, linked, not tracking | TRUE | `assets/ios/PrivacyInfo.xcprivacy:132-143`; the comment identifies the date of birth at lines 17-18. |
| Privacy policy URL is set | OWNER-ONLY | URL is identified as `https://ebirforms.buwiz.com/privacy`; only the owner can enter it in App Store Connect. |
| Answers entered and published | OWNER-ONLY | App Store Connect is never opened by this job. |
