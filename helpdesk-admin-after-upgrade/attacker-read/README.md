# Attacker read: 096d9c779 legacy-credential retirement

Exact tree: `096d9c779` (`rehearse/helpdesk-admin-after-claim`). Real-app drives: macOS, gpui-agent, mock accounts, no auth bypass, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`.

## Answers

| question | verdict | evidence |
|---|---|---|
| (a) recovery-key / computer-login opener with no owner PIN | **Safe in the visible app** | After a recovery-key claim the same launch shows `set-pin-page`, not Home: `evidence/recovery/02-recovery-claim/005-set-pin-same-launch.png` (214 ms after the key). Quit/relaunch before choosing a PIN again forces `set-pin-page`: `evidence/recovery/03-relaunch-before-pin/relaunch-part-2-shots/001-set-pin-forced.png`; no owner-lock page or frame. There is no skip control. Setting `2468` twice opens Home. The shell rule is `nsh/shell/lockEvents.ts:54-57` (`no PIN + no credential => gate "set"`) and `nsh/screens/auth/Locked.tsx:41-42` (Set PIN in front). `migration.tsx:263-265` starts an explicit admin session only when the owner gate is `open`; in this window it is `set`. Main's no-PIN end state uses the same gate rule, so 096d9c779 is not worse there. |
| (b) credential not typed is deleted; nothing may ask for it afterwards | **No lock-out found; one confusing repeat** | A PIN+authenticator locked fixture was opened with the authenticator. The deleted legacy PIN was never requested. The retained authenticator is requested once more on the owner lock (`evidence/authenticator/02-totp-claim/006-owner-lock-after-claim.png`, six-box “Authenticator code”) because `owner_lock_state` has `needs_totp` until `verify_owner_totp` marks it proven (`owner_lock_module.rs:211-216,470-481`). Re-entering it reaches forced Set PIN (`010-set-pin-after-totp.png`), then Home (`014-home.png`). After relaunch the new owner PIN `2468` opens Home and no help-desk Sign-in page appears (`03-relaunch/relaunch-part-2-shots/003-home.png`). For a PIN claim, the typed PIN becomes the owner PIN; `needs_totp` is false whenever a PIN exists (`owner_lock_module.rs:212-216`), and `auth_state` hides legacy admin PIN/TOTP once an owner PIN exists (`bir_module.rs:1928-1944`). |
| (c) solo root PIN used elsewhere | **True, but not a new hole** | In solo, `retire_legacy_admin_pin` clears the root taxpayer row (`bir_module.rs:1052-1058`). The same row is the first profile-export PIN source (`crates/bir-core/src/export.rs:66-79`), and `export_profile` treats no PIN as ungated (`bir_module.rs:5112-5156`). This is already true on main whenever an owner PIN retires the solo legacy PIN; 096 extends the same state to recovery-key/computer-login openers. No export was shown reachable without passing the owner gate. |
| (d) claim finishing outside the direct Done branch | **Real hole; answered by author** | Not re-tested here by instruction. The direct branch retires at `room_session.rs:342-345`; the resume path in `session.rs:1772-1786` and the duplicate branch at `room_session.rs:307-318` do not. |
| (e) failure to retire | **Real silent lock-out edge** | `retire_legacy_admin_pin/totp` run through `with_lock_database`, which first requires a signed-in account (`bir_module.rs:1115-1120`). The desktop Sign Out menu is available while unlocked (`nsh/shell/desktop/menu_model.ts:338`). If sign-out lands during the blocking claim, retirement fails and is only logged (`room_session.rs:272-282`); then `unlock_after_legacy_success` refuses to bind the owner unlock because the epoch moved (`room_session.rs:246-261`). The file has moved and the key is spent, no owner PIN exists, and the unknown legacy PIN can remain as the next ghost lock with no user-visible explanation. |
| (f) retire deleting credentials of an already occupied room | **No normal path found** | Core marks a non-empty existing room as an offer (`crates/bir-core/src/legacy_claim/mod.rs:1115-1132`). A locked file in that state becomes `OfferStart::Locked` (`mod.rs:1197-1205`), and the host offer branch calls `offer.add` with no retirement (`room_session.rs:354-384`). The retire runs only in the first-claim `Start::Locked` branch (`room_session.rs:326-352`), which is the empty-room path. |

## Host tests run at exact 096d9c779

- `claim_by_recovery_key_retires_the_legacy_pin_the_person_never_typed`: pass (`host-tests/claim_by_recovery_key.log`)
- `owner_pin_first_then_helpdesk_claim_leaves_the_old_pin_dead`: pass (`host-tests/owner_pin_first.log`)
- `auth_state_reads_no_admin_pin_once_the_owner_pin_exists`: pass (`host-tests/auth_state_owner_pin.log`)
- `retired_legacy_admin_verbs_refuse_while_the_owner_pin_exists`: pass (`host-tests/retired_verbs.log`)

## Real-app evidence

- Recovery-key flow: `evidence/recovery/report.json` — 3/3 recipes pass.
- Authenticator flow: `evidence/authenticator/report.json` — 3/3 recipes pass.

## Harness notes

Product code was not changed. The copied harness files in `harness/` document the unpushed runner/recipe scaffolding:

- `watch096recovery.py` inserts the invented recovery-key hash `ABCD-EFGH-JKLM-NPQR` into the planted scratch fixture before it is claimed.
- `watch096totp.py` inserts the invented authenticator secret `JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP` into the planted scratch fixture.
- `runner096.patch` computes the current TOTP at each recipe invocation for `$totp_now` and permits only these fixed mock-fixture secrets in the specific lock fields. It also carries the earlier help-attack harness allowances; those do not alter product code.
