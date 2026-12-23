# Export-compliance answers for all three stores (1.0.3)

Apple, Google and Microsoft each ask what encryption the app uses. This file is the factual basis, from the code, for those answers. It does not give legal conclusions: every row that needs the owner's own confirmation or counsel is marked OWNER, and every answer the repository cannot prove is UNPROVEN with what would prove it.

## What encryption the app uses, and for what

| Use | Mechanism | Evidence |
|---|---|---|
| Sign-in and account traffic with Buwiz | TLS (HTTPS) with rustls | reqwest with `rustls-tls` in `crates/bir-submit/Cargo.toml` |
| The filing relay and receipts | TLS (HTTPS), same client | Same rows; the envelope itself is sealed as below |
| Sealing a return on the device before it leaves for filing | HPKE (RFC 9180) base mode, DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305, `info` bound to the ticket; the relay stores the envelope and cannot open it | `crates/bir-submit/src/seal.rs`; applied in `crates/bir-submit/src/client.rs` (`seal::seal`) |
| Handing the return to the BIR's server | The connections run through the device. Buwiz's sending service asks the BIR's server where to upload over HTTPS, with plain HTTP as its fallback, then uploads over SSH; the app passes the bytes along without reading them | `crates/bir-submit/src/pipe.rs`; `PRIVACY_POLICY.md` section 3, step 4 |
| Reading the user's BIR-confirmation mailbox | TLS (native-tls) IMAP | `crates/bir-core/src/email/fetcher.rs` |
| Account tokens at rest | macOS, Windows and Linux: the operating system's own keychain/credential store, and a private file beside the app's database. iPhone, iPad and Android: that file only, in the app's own folder. The app does not encrypt the file itself | `crates/bir-core/src/cloud_account.rs` |
| The local database | NOT encrypted: the store app builds plain SQLite with no database key | the plain-SQLite test in `nsh/src/lib.rs`; SQLCipher exists only as an off-by-default feature of the core crate (`sqlcipher` in `crates/bir-core/Cargo.toml`) |
| Custom or proprietary algorithms | None — every mechanism above is a published standard (TLS, HPKE/RFC 9180, X25519, HKDF-SHA256, ChaCha20-Poly1305) implemented by maintained libraries | `crates/bir-submit/src/seal.rs`; the Cargo rows above |

## Apple's export question

`nsh/nsh.json` already ships `"ITSAppUsesNonExemptEncryption": false` in the iOS bundle.

What `ITSAppUsesNonExemptEncryption = false` asserts: the app uses no encryption at all, or only encryption that is exempt from the U.S. export documentation requirements — it is the developer's legal assertion to Apple, not a fact a repository can certify.

The factual case behind the assertion:

- TLS for transport is the kind of encryption Apple's own export-compliance guidance treats as exempt when it is limited to securing the connection.
- The HPKE sealing is content encryption done by the app itself, not merely transport encryption. Whether it stays inside the mass-market/standard-algorithm exemptions, or instead needs an annual self-classification report to the U.S. Bureau of Industry and Security, is a legal determination about an unreleased artifact's distribution: **OWNER**. What would resolve it: counsel's reading of the current EAR Category 5 Part 2 notes against the sealing row above — there is no repository evidence that decides it, so the honest state is UNPROVEN until the owner confirms which exemption or filing applies.
- France has its own declaration requirement for apps distributed there using encryption: **OWNER** confirms whether a declaration applies to this distribution.

If counsel decides the sealing is not exempt-only, `ITSAppUsesNonExemptEncryption` must change and Apple's follow-up questions answered accordingly: that decision is the owner's, and this file only records the facts it stands on.

## Google Play and Microsoft Partner Center

Both consoles ask a narrower version of the same question. The factual table above is the whole answer for both: TLS for every connection to Buwiz and to a mailbox, HPKE sealing of filed returns on the device, SSH for the upload to the BIR (run by Buwiz's service through the device), account tokens as in the table, an unencrypted local database, and no proprietary cryptography. Any legal classification beyond those facts is **OWNER**.

## What nobody may answer from this file alone

- The legal exemption classification (see above): OWNER.
- The behavior of Buwiz's servers under export rules: outside this repository, UNPROVEN here.
- Anything about the exact unreleased store artifacts: re-verify against the final builds at the release cut, as the review-notes re-audit line requires.
