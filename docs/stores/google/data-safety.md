# Google Play Data safety answers for 1.0.0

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
| Email address | Yes | Same operational processing answer | Buwiz sign-in and BIR confirmation address | Required | `crates/bir-core/src/email_sign_in.rs:376`; `crates/bir-submit/src/client.rs:971` |
| Address | Yes | Same | Taxpayer registration data and filing | Required where the form carries it | `crates/bir-core/src/forms/form_1601c_xml.rs:71` |
| Phone number | Yes | Same | Taxpayer contact data and filing | Required where the form carries it | `crates/bir-core/src/forms/form_1601c_xml.rs:83` |
| User IDs | Yes | Same | Buwiz account session | Required | `crates/bir-core/src/cloud_account.rs` `/me` handling |
| Device or other IDs | Yes | Same | device registration/signing and abuse-resistant filing | Required | `crates/bir-core/src/install_id.rs:1`; `crates/bir-submit/src/client.rs:691` |
| Financial info | Yes | Same | tax amounts and financial fields in filed returns | Required for the relevant return | `crates/bir-core/src/form.rs`; `crates/bir-core/src/bir_xml.rs` |
| Other personal info / date of birth | Yes | Same | forms that carry birth date | Required only for those forms | `crates/bir-core/src/forms/form_1701q_xml.rs:284` |
| Diagnostics | Answer only after owner confirms the server relay reachability/outcome record. The app itself has no analytics, crash reporting or remote logging; local logs remain on device | — | — | — | `crates/bir-core/src/logging.rs`; `crates/bir-core/src/log_files.rs:23` |
| Contacts, camera, microphone, location, precise files/media access | No | No | not requested | — | bundle allows only `INTERNET`, `POST_NOTIFICATIONS`, `ACCESS_NETWORK_STATE` and the app's own receiver permission (`scripts/android_bundle.py:31`) |

## Declared Android permissions

`android.permission.INTERNET`, `android.permission.POST_NOTIFICATIONS` and `android.permission.ACCESS_NETWORK_STATE`, plus the app's own `com.buwiz.ebirforms.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` (`scripts/android_bundle.py:31`). Do not declare contacts, camera, microphone, location, photos or files access in Play Console.

- `ACCESS_NETWORK_STATE` is a normal install-time permission: no prompt, nothing collected. The runtime reads the default network's state to know whether the device is online; the Data safety answers do not change.
- `com.buwiz.ebirforms.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` is the app's own signature permission, defined at protection level signature: only another app signed with our own signing key could ever hold it, and no such other app exists. It keeps the app's runtime-registered receivers private to the app on Android 12 and below. The Data safety answers do not change.
