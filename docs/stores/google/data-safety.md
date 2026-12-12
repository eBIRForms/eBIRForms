# Google Play Data safety answers for 1.0.0

> **When to apply these answers.** Only with the first store build that contains the TIN verification feature, and only once the live policy at `https://ebirforms.buwiz.com/privacy` describes the verification photos and papers. That happens with the server deploy that carries the new policy. This sheet depends on #1222: its `PRIVACY_POLICY.md` section 1 citations point at the repo copy that #1222 updates, and #1222 merges with or after that deploy. Until both are true, keep the answers of the build that is live.

Answer Play Console consistently with this sheet and `PRIVACY_POLICY.md`. Google asks per data type whether data is collected, shared, processed ephemerally, required or optional, and why; server-side retention details are owner-confirmed service facts, not claims this app repository can prove.

## High-level answers

| Question | Answer |
|---|---|
| Does the app collect or share user data? | Yes, it collects data; it does not share data for advertising or sale |
| Encrypted in transit? | Yes for Buwiz account and relay connections; the filing protocol's possible BIR plain-HTTP first lookup is disclosed in the privacy policy |
| Can users request deletion? | Yes: `https://ebirforms.buwiz.com/delete-account` |
| Data shared with third parties? | No advertising/analytics sharing. Operational processors named in the privacy policy are service providers, not independent advertising recipients |
| Security practices | Follow the policy exactly; do not claim encrypted local storage. The local database is a standard unencrypted SQLite file |

## Data types

| Play data type | Collected? | Shared? | Why | Required/optional | Evidence in app |
|---|---:|---:|---|---|---|
| Name | Yes | No independent sharing; processors carry service traffic | Taxpayer registration data and filing | Required to file the forms that carry it | `crates/bir-core/src/profile.rs:474`; `crates/bir-core/src/forms/form_1601c_xml.rs:66` |
| Email address | Yes | Same operational processing answer | Buwiz sign-in and BIR confirmation address | Required | `crates/bir-core/src/email_sign_in.rs:376`; `crates/bir-submit/src/client.rs:1038` (the send's ticket request carries the confirmation address) |
| Address | Yes | Same | Taxpayer registration data and filing | Required where the form carries it | `crates/bir-core/src/forms/form_1601c_xml.rs:71` |
| Phone number | Yes | Same | Taxpayer contact data and filing | Required where the form carries it | `crates/bir-core/src/forms/form_1601c_xml.rs:83` |
| User IDs | Yes | Same | Buwiz account session | Required | `crates/bir-core/src/cloud_account.rs` `/me` handling |
| Device or other IDs | Yes | Same | device registration/signing and abuse-resistant filing | Required | `crates/bir-core/src/install_id.rs:1`; `crates/bir-submit/src/client.rs:691` |
| Financial info | Yes | Same | tax amounts and financial fields in filed returns | Required for the relevant return | `crates/bir-core/src/form.rs`; `crates/bir-core/src/bir_xml.rs` |
| Other personal info / date of birth | Yes | Same | forms that carry birth date | Required only for those forms | `crates/bir-core/src/forms/form_1701q_xml.rs:284` |
| Diagnostics | Answer only after owner confirms the server relay reachability/outcome record. The app itself has no analytics, crash reporting or remote logging; local logs remain on device | — | — | — | `crates/bir-core/src/logging.rs`; `crates/bir-core/src/log_files.rs:23` |
| Photos (Photos and videos) | Yes | Same | TIN verification: photos of the TIN ID, government ID or Form 2303 and a selfie. Sent to the Buwiz account server, encrypted there, and deleted as `PRIVACY_POLICY.md` section 1 says. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. No computer reads or compares the selfie. The app keeps them in memory only, never on disk, until the profile is created or the draft is dropped. A photo sent from a phone through the hand-off link goes straight from the phone's browser to the Buwiz account server and never passes through the app. Purposes: App functionality; Account management; Fraud prevention, security, and compliance | Optional for the app (a tax profile can be made without them); required to verify a TIN, which sending a return needs | `nsh/screens/taxpayer/VerificationSection.tsx:152` (pick), `:173` (camera); `nsh/screens/taxpayer/verification.ts:1` (memory only); `crates/bir-submit/src/verification.rs:362` (upload) |
| Files and docs | Yes | Same | TIN verification: the same papers sent as PDF files (never the selfie). Same storage, encryption, automatic text reading and deletion as photos. Same purposes: App functionality; Account management; Fraud prevention, security, and compliance | Same as photos | `nsh/screens/taxpayer/VerificationSection.tsx:157`; `crates/bir-submit/src/verification.rs:362` |
| Contacts, microphone, location | No | No | not requested | — | bundle allows only `INTERNET`, `POST_NOTIFICATIONS`, `ACCESS_NETWORK_STATE` and the app's own receiver permission (`scripts/android_bundle.py:32`) |

Account management is declared for photos and files because the papers verify a TIN on the person's own Buwiz account, which Google's definition (the setup or management of a user's account with the developer) covers. Declaring a purpose that applies is safe; leaving one out is not.

## Declared Android permissions

`android.permission.INTERNET`, `android.permission.POST_NOTIFICATIONS` and `android.permission.ACCESS_NETWORK_STATE`, plus the app's own `com.buwiz.ebirforms.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` (`scripts/android_bundle.py:32`). Do not declare contacts, camera, microphone, location, photos or files access permissions in Play Console.

- Photos and files are still declared as collected data types above, because the papers leave the device. The app asks for no permission to get them: the person picks a file through the system picker, or takes a photo in the system camera app through `IMAGE_CAPTURE`, an intent query that asks for no permission (`scripts/android_bundle.py:40`).

- `ACCESS_NETWORK_STATE` is a normal install-time permission: no prompt, nothing collected. The runtime reads the default network's state to know whether the device is online; the Data safety answers do not change.
- `com.buwiz.ebirforms.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` is the app's own signature permission, defined at protection level signature: only another app signed with our own signing key could ever hold it, and no such other app exists. It keeps the app's runtime-registered receivers private to the app on Android 12 and below. The Data safety answers do not change.
