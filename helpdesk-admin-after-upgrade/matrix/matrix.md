# Upgrade lockout matrix, batch10 `6c7d70121` vs `ab8ad65bf`/`5efbd4e3f`

Fixture construction: `legacy_fixture` generated the CLI `locked` helpdesk fixture or `solo` fixture; throwaway sqlite mutation then normalised each copy. Helpdesk credentials are settings `app_lock_pin_hash` (SHA256 legacy hash of invented PIN `1357`), `app_totp_secret` (`JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP`) and `admin_recovery_key_hash` (invented key `ABCD-EFGH-JKMN-PQRS`). Solo credentials are the same PIN/TOTP values on taxpayer row `111111114`; recovery is the same setting. `none` removes PIN/TOTP/recovery. Manifest: `artifacts/fixture-manifest.json`; mutator: `artifacts/mutate_fixture.py`.

Solo and helpdesk follow the same lock logic. Solo differs in the admin sign-in TIN (`111111114` in the generated fixture) and credential storage (`taxpayers` row); helpdesk uses admin TIN `000-000-000` and settings. Outcomes below therefore apply to both modes unless noted.

Status meanings: PASS = after quit/relaunch the correct owner secret reaches Home with admin capability; SIGNIN-STUCK = owner unlock is followed by Sign in and correct legacy admin credentials are refused (`Wrong TIN or PIN. Try again.` for PIN); OWNER-STUCK = relaunch asks for a legacy credential the recovery-key user plausibly does not know, with no working recovery/reset path in batch10; COND = depends on knowing that legacy credential.

## Account initially has no owner PIN (real upgrade)

| older credentials / opening method | before `6c7d70121` | after `ab8ad65bf` |
|---|---|---|
| none | PASS. No legacy lock; first entry asks Set PIN, that PIN reopens. | PASS, same. |
| PIN, opened by PIN `1357` | SIGNIN-STUCK. Typed PIN becomes owner PIN and initial Home works; relaunch owner PIN succeeds, then Sign in refuses the same admin PIN. Known case. | PASS. Real-app proof: owner PIN page -> Home, no Sign in. |
| PIN, opened by recovery key | COND. Same-launch Home; no owner PIN written. If old PIN is known, typing it at relaunch adopts it and PASS. If not known, OWNER-STUCK. | COND, same. Real-app proof on PIN+TOTP variant: same-launch frame; relaunch `Unlock eBIRForms`; `0000` -> `Wrong PIN.`; `1357` -> frame. |
| authenticator only, opened by authenticator | SIGNIN-STUCK after the forced owner-PIN setup: owner lock asks the authenticator, then Set PIN; once PIN exists the unretired TOTP still shows in auth_state and verify_admin_totp refuses. | PASS. Real-app proof: authenticator is asked again at owner lock, then Set PIN; after `2468` is set and the app is relaunched, `2468` reaches frame with no Sign in. |
| authenticator only, opened by recovery key | COND. If authenticator is known, same as above (then SIGNIN-STUCK before). If not, OWNER-STUCK. | COND. If authenticator is known, PASS after Set PIN; if not, OWNER-STUCK. |
| PIN+authenticator, opened by PIN | SIGNIN-STUCK (known case; PIN is adopted but both unretired rows remain). | PASS. |
| PIN+authenticator, opened by authenticator or recovery key | COND. No owner PIN is written; because a legacy PIN exists the room treats it as the owner PIN and does not ask for a replacement. If the PIN is known, typing it adopts it, then before remains SIGNIN-STUCK because TOTP is unretired. If the PIN is not known, OWNER-STUCK. | COND. If the PIN is known, PASS after adoption/masking. If not, OWNER-STUCK. This is the principal still-stuck-after-fix cell. |

## Account already has owner PIN `2468` before the older file is claimed

For every row the user must first unlock with `2468`; only then can the legacy file be opened. The opening method no longer changes the end state because `legacy_unlock_try` does not overwrite an existing owner PIN.

| older credentials | before `6c7d70121` | after `ab8ad65bf` |
|---|---|---|
| none | PASS | PASS |
| PIN | SIGNIN-STUCK | PASS |
| authenticator only | SIGNIN-STUCK | PASS |
| PIN+authenticator | SIGNIN-STUCK | PASS |

No worse-after-fix cell was found in this matrix: the owner-PIN holder is already the person who unlocks the room before the migration is reachable, so masking retired legacy admin facts does not grant admin rights to a non-owner in this path.

## Runtime evidence actually captured

1. After-fix known PIN case, real app/runner: `artifacts/after-known-helpdesk-pin/report.md` — 3/3 recipes pass; screenshots include owner page and Home with no Sign in.
2. After-fix helpdesk PIN+TOTP opened by recovery, real app/custom gpui harness: `artifacts/after-helpdesk-recovery-harness3/result.json` — pass. Semantic snapshots: same-launch `frame`, relaunch `owner-lock-page`, wrong PIN exact `Wrong PIN.`, correct legacy PIN `1357` reaches `frame`.
3. After-fix helpdesk authenticator-only opened by authenticator, real app/custom gpui harness: `artifacts/after-helpdesk-totp-harness/result.json` — pass; snapshots show owner lock after claim, Set PIN, frame after Set PIN, owner lock after relaunch, frame after `2468`.
4. The normal agent invoke surface does not expose `auth_state` or `owner_lock_state`; matrix state above is therefore host-code-level plus sqlite inspection. In the recovery run the room database still had `app_lock_pin_hash` and `app_totp_secret`, while `owner_lock.pin_phc` was NULL before relaunch.
