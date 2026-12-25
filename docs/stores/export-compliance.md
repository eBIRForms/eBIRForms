# Export-compliance answers for all three stores (1.0.3)

Apple, Google and Microsoft each ask what encryption the app uses. This file is the factual basis, from the code, for those answers. It does not give legal conclusions: every row that needs the owner's own confirmation or counsel is marked OWNER, and every answer the repository cannot prove is UNPROVEN with what would prove it.

## What encryption the app uses, and for what

| Use | Mechanism | Evidence |
|---|---|---|
| Sign-in and account traffic with Buwiz | TLS (HTTPS) with rustls | reqwest with `rustls-tls` in the root `Cargo.toml` (sign-in, `crates/bir-core/src/cloud_account.rs`) and in `crates/bir-submit/Cargo.toml` (account and filing) |
| The filing relay and receipts | TLS with rustls: HTTPS as above, and a secure WebSocket (`tokio-tungstenite`) for the relay | `crates/bir-submit/Cargo.toml` and `crates/bir-submit/src/client.rs`; the envelope itself is sealed as below |
| Sealing a return on the device before it leaves for filing | HPKE (RFC 9180) base mode, DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305, `info` bound to the ticket; the relay stores the envelope and cannot open it | `crates/bir-submit/src/seal.rs`; applied in `crates/bir-submit/src/client.rs` (`seal::seal`) |
| Handing the return to the BIR's server | The connections run through the device. Buwiz's sending service asks the BIR's server where to upload over HTTPS, with plain HTTP as its fallback, then uploads over SSH; the app passes the bytes along without reading them | `crates/bir-submit/src/pipe.rs`; `PRIVACY_POLICY.md` section 3, step 4 |
| The return in the BIR's file format | AES-256-CBC, the way the BIR's own program does it. The app makes this form of the return on the device but does not send it: it sends the sealed return, and Buwiz's sending service makes the file for the BIR | `crates/bir-core/src/crypto.rs`; `store_session` in `crates/bir-core/src/background_cron.rs` |
| Signatures and the PIN | Ed25519 signs the device's requests and checks receipts and the list of trusted keys; Argon2id hashes the PIN | `device.rs`, `receipt.rs` and `trust.rs` in `crates/bir-submit/src`; `crates/bir-core/src/pin.rs` |
| Reading the user's BIR-confirmation mailbox | TLS (native-tls) IMAP | `crates/bir-core/src/email/fetcher.rs` |
| Account tokens at rest | macOS, Windows and Linux: the operating system's own keychain/credential store, and a private file beside the app's database. iPhone, iPad and Android: that file only, in the app's own folder. The app does not encrypt the file itself | `crates/bir-core/src/cloud_account.rs` |
| The local database | NOT encrypted: the store app builds plain SQLite with no database key | the plain-SQLite test in `nsh/src/lib.rs`; SQLCipher itself is only an off-by-default feature of the core crate (`sqlcipher` in `crates/bir-core/Cargo.toml`) |
| Taking over the encrypted database of version 0.1, on Mac, Windows and Linux only | AES-256-CBC, HMAC-SHA512 and PBKDF2, the published SQLCipher 4 format. The app reads that database once and keeps the data in its own, unencrypted one | `crates/bir-core/src/sqlcipher_import.rs`; `stage_first_app_database` in `crates/bir-app-api/src/session.rs` |
| Custom or proprietary algorithms | No algorithm of our own. TLS, SSH, HPKE (RFC 9180), X25519, HKDF-SHA256, ChaCha20-Poly1305, AES-256, HMAC-SHA512, PBKDF2, Ed25519 and Argon2id are published standards implemented by maintained libraries. The BIR's file format uses AES-256, but its key and its last block follow the BIR program's own way: OWNER decides how to answer for it | `crates/bir-submit/src/seal.rs`; `crates/bir-core/src/crypto.rs`; the Cargo rows above |

## Apple's export question

`nsh/nsh.json` already ships `"ITSAppUsesNonExemptEncryption": false` in the iOS bundle.

What `ITSAppUsesNonExemptEncryption = false` asserts: the app uses no encryption at all, or only encryption that is exempt from the U.S. export documentation requirements — it is the developer's legal assertion to Apple, not a fact a repository can certify.

The factual case behind the assertion:

- TLS for transport is the kind of encryption Apple's own export-compliance guidance treats as exempt when it is limited to securing the connection.
- The HPKE sealing is content encryption done by the app itself, not merely transport encryption. Whether it stays inside the mass-market/standard-algorithm exemptions, or instead needs an annual self-classification report to the U.S. Bureau of Industry and Security, is a legal determination about an unreleased artifact's distribution: **OWNER**. What would resolve it: counsel's reading of the current EAR Category 5 Part 2 notes against the sealing row above — there is no repository evidence that decides it, so the honest state is UNPROVEN until the owner confirms which exemption or filing applies. The same question covers the return in the BIR's file format.
- France has its own declaration requirement for apps distributed there using encryption: **OWNER** confirms whether a declaration applies to this distribution.

If counsel decides the sealing is not exempt-only, `ITSAppUsesNonExemptEncryption` must change and Apple's follow-up questions answered accordingly: that decision is the owner's, and this file only records the facts it stands on.

## Google Play and Microsoft Partner Center

Both consoles ask a narrower version of the same question. The factual table above is the whole answer for both: TLS for every connection to Buwiz and to a mailbox, HPKE sealing of filed returns on the device, AES-256 for the return in the BIR's file format and to take over the encrypted database of version 0.1, Ed25519 signatures, an Argon2id hash of the PIN, SSH for the upload to the BIR (run by Buwiz's service through the device), account tokens as in the table, an unencrypted local database, and no algorithm of our own. Any legal classification beyond those facts is **OWNER**.

## What nobody may answer from this file alone

- The legal exemption classification (see above): OWNER.
- The behavior of Buwiz's servers under export rules: outside this repository, UNPROVEN here.
- Anything about the exact unreleased store artifacts: re-verify against the final builds at the release cut, as step 1 of `apple/README.md` and `microsoft/README.md` requires.
