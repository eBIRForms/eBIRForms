# Windows help-desk upgrade lockout proof

Exact source commit `6c7d701217a547adad0b3c9b8d40ee277c3d456f` (`origin/rehearse/batch10-pre`), clean checkout; pinned `nsh 0.6.1 (88cc9f2)`; build target `C:\helpdesk-upgrade-target`.

Environment: visible Windows app driven through gpui-agent where available, loopback mock accounts only, no `BIR_AUTH_BYPASS`, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` never set. No production relay, production account server, real BIR, real taxpayer, password, token, or keychain was used.

Real old app: the v0.2.0 Windows x86_64 zip asset did run on this machine. Zip SHA-256 `ba221c2faa32f8c9fb95fd06969340d699a385894e545a2398719f2acc7ff8ad`; extracted `eBIRForms.exe` SHA-256 `cb777cf54f7cb034cdd97d0bb92ff280d81de33303c34f82a46a112b1ecbcffb`. The committed `legacy-v020-lock` fallback was not needed; it is a “Just me” database (`access_mode=solo`), not help desk.

## Result table

| row | page after relaunch | sentence | can the person reach their data? |
|---|---|---|---|
| W1 fixture help-desk admin | help-desk Sign in after owner PIN `1357` | `Wrong TIN or PIN. Try again.` for `000000000` + `1357` | **No** admin/owner route found |
| W1 fixture client with PIN | same stuck Sign-in page | no `Client sign-in is off.` text | **Yes**, `123456788` + `2222` reaches only client-scoped Home/Settings |
| W2 real-v0.2.0 help-desk admin | help-desk Sign in after owner PIN `1357` | `Wrong TIN or PIN. Try again.` for `000000000` + `1357` | **Yes, only by genuine recovery key**: `B6V1-N0JC-SFHR-PAPK` reaches help-desk admin frame/Settings |
| W2 real-v0.2.0 client with PIN | same stuck Sign-in page | no `Client sign-in is off.` text | **Yes**, `123456788` + `2222` reaches only client-scoped Home/Settings |
| W2 real-v0.2.0 client without PIN | same stuck Sign-in page | attempted PIN: `Wrong TIN or PIN. Try again.`; admin override: `Wrong admin PIN or code. Try again.` | **No**; the specific sentence `That taxpayer has no PIN yet. Ask the admin to open it.` did not appear |
| W3 real-v0.2.0 “Just me” owner | no upgraded relaunch exists: the first migration stays on `This older data is locked.` | correct old PIN `2468` is rejected with `That did not open the older data.` | **No** in this proof; owner-PIN relaunch is untestable because migration never completes |
| W4 client sign-in from W1 stuck state | client Home | no `Client sign-in is off.` text | **Yes**, but only in that client's scope |

## W1: locked help-desk fixture

First upgrade with legacy admin PIN `1357` reached Home. Sidebar line: `Help desk admin` / `TIN 000-000-000`. Settings opened.

After quit/relaunch the owner PIN page accepted `1357`, then showed help-desk Sign in: `Enter your TIN and your PIN. The help desk admin signs in with TIN 000-000-000.` Admin TIN `000000000` + PIN `1357` failed with `Wrong TIN or PIN. Try again.`

Other controls:

- empty recovery submit: `Type the recovery key you wrote down when the admin PIN was set.`
- bogus recovery `AAAA-BBBB-CCCC-DDDD`: `That recovery key does not match. Check it and try again.`
- computer-login control label on Windows is still `Use my Mac login instead`; result: `Mac login was cancelled or did not match.` (the real OS prompt is intentionally suppressed in `EBIR_TEST_ENV=1`)
- client `123456788`, Forgot PIN/admin override, admin PIN `1357`: `Wrong admin PIN or code. Try again.`
- client `123456788` + its own PIN `2222`: reached client Home as `Legacy Fixture Taxpayer` / `TIN 123-456-788`; client-scoped Settings opened

No admin/owner route to Home or Settings was found. The alternate authenticator-code mode was not testable because this fixture seeds no authenticator secret. Taxpayer `111111114` was not separately probed in W1 because this fixture gives it no PIN; the no-PIN case is covered by W2's real-release data.

## W2: data made by the real released v0.2.0 Windows app

The release app was set up through its own UI as “I help other taxpayers” with invented scratch data only: admin PIN `1357`; recovery key `B6V1-N0JC-SFHR-PAPK`; taxpayer `123456788` / `Real Client PIN` with PIN `2222`; taxpayer `111111114` / `Real Client No PIN` without a PIN. Preserved pre-upgrade database SHA-256 `d0ed1c4386c28e4c398966170cac6684a0658793fabf65d4ec8a7567f44d3d94` (`w2/old-app-valid.db`).

The first upgraded run reached admin Home, restored both UI-created taxpayers, showed `Help desk admin` / `TIN 000-000-000`, and opened Settings. After quit/relaunch, owner PIN `1357` led to the same help-desk Sign-in page. Admin PIN sign-in, bogus recovery, computer login, and admin override all failed with the same sentences as W1. The genuine release recovery key `B6V1-N0JC-SFHR-PAPK` did unlock the help-desk admin frame/Settings.

The client with PIN `123456788` + `2222` reached client scope as `Real Client PIN` and opened client Settings. The client without PIN (`111111114`) did not enter: an attempted PIN produced `Wrong TIN or PIN. Try again.`, and Forgot/admin override with admin PIN `1357` produced `Wrong admin PIN or code. Try again.` The no-PIN-specific sentence `That taxpayer has no PIN yet. Ask the admin to open it.` did not appear.

## W3: real v0.2.0 “Just me” data

A separate real-release UI setup created `222222225` / `Solo Owner Test` in “Just me” mode and saved PIN `2468`; the app showed `PIN saved. Sign-in asks for it from now on.` Preserved pre-upgrade database SHA-256 `c8bfedf276a664a4dd56b8a35f5f8106a54ff60a8ecee121e75da88df1a7d3f4` (`w3/old-app-valid.db`).

On the first upgrade attempt, the corrected harness typed the real old PIN `2468`. The app remained on `This older data is locked.` and showed `That did not open the older data.` This is a product failure, not a harness PIN typo: the first incorrect run was corrected and rerun with `2468` everywhere. Since migration never completed, there was no upgraded owner-PIN state to relaunch.

## Harness caveats

The stock runner cannot plant an arbitrary database in mock rooms mode. For W2/W3 the exact preserved UI-created database bytes were copied over the runner scratch `bir_data.db` immediately after fixture planting and before migration. No SQL rows or settings were edited for the valid proof. This is not literally the same pathname as the original release run, but it is the exact preserved database content.

The runner marks some final relaunch recipes failed because its same-device post-proof calls `app.info`, which is unavailable while the app is at Sign in. The recipe-visible pages and direct probes are preserved in the screenshots, node text, receipts, and recordings here.

## Artifact index

- `recordings/w1-helpdesk-upgrade-lockout.mp4` — W1 fixture proof
- `recordings/w2-real-release-ui-setup-and-upgrade.mp4` — real v0.2.0 UI setup and original W2/W3 pass (the initial W3 PIN segment is superseded)
- `recordings/w23-correction-proof.mp4` — corrected W3 PIN proof and W2 client-TIN probes; authoritative for those corrections
- `w1/` — fixture screenshots, visible-text node dumps, receipts, runner report/log, suite and recipes
- `w2/` — real-release help-desk database, recovery-key evidence, screenshots, visible-text node dumps, receipts, runner report/log, suite and recipes
- `w3/` — real-release solo database, corrected PIN rejection screenshot, corrected runner report/log/receipt, suite and recipes
