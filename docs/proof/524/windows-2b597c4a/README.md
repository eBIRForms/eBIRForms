# #524 Windows owner-lock older-data proof at `2b597c4a`

Windows gpui-agent proof on `origin/rehearse/524-box9-add` at exactly `2b597c4a58ce4050c4cd351401a7b64bb30646c9` (`shell: reopen migration pages after owner unlock`). Loopback mock accounts, scratch device data, no auth bypass, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`; nothing live was sent. The Windows session was never locked and firewall profiles were not touched.

`524-windows-desktop-redacted.mp4` is the whole four-row recording. The sign-in/PIN entry area is blacked out during the four sign-in/PIN-entry intervals so no sign-in code or PIN digit is published; the migration evidence portions are unmodified. Raw sign-in setup is still visible in the gpui-agent receipts.

## Result table

| Row | Verdict | Seconds from PIN to page | On-screen text and facts |
|---|---:|---:|---|
| 1. Unlocked older file, Add | **FAIL before restart; PASS after restart** | owner PIN `2468` → offer in **0.353 s**; Add → Home in **0.314 s**; second owner PIN → Home in **0.494 s** | Owner lock came first; no offer or frame behind it. Offer text: “Tax profiles from an older version of eBIRForms were found on this device.” Add showed **“Restored 6 items.”** Immediate Home had the legacy `0619E` deadline but “Each taxpayer at a glance” held only `EXISTING ACCOUNT TAXPAYER`. The profile picker had no “Switch taxpayer” rows for `111-111-114` or `123-456-788`, so neither could be opened there. Going to Form library and back did not change Home. After quit/relaunch + owner PIN, the glance list showed all three rows: `EXISTING ACCOUNT TAXPAYER`, `Legacy Fixture Taxpayer 111-111-114`, and `Legacy Fixture Taxpayer 123-456-788`. A read-only SQLite backup copy of the room database contained **3 taxpayer profiles**: `000123453`, `111111114`, `123456788`. |
| 2. Locked older file, owner PIN then old PIN | **PASS** | owner PIN `2468` → old-file PIN page in **0.235 s**; old PIN `1357` → Home in **0.362 s** | Owner lock came first; the old-file PIN page was not reachable before it. After `2468`, the page read “This older data is locked.” / “Open it with its old PIN, authenticator code or recovery key. Not mine leaves it exactly where it is and opens an empty room.” / “Old PIN”. After `1357`, the toast was **“Restored 6 items.”** Home immediately showed all three glance rows: A's own taxpayer and both older taxpayers. |
| 3. Nothing pending | **PASS** | owner PIN `2468` → Home in **0.406 s** | Owner lock came first. `2468` went straight to Home; neither `migration-offer` nor `legacy-unlock` appeared. Home showed only `EXISTING ACCOUNT TAXPAYER`; the empty deadlines line was “Deadlines show here once a taxpayer has forms for a tax year.” |
| 4. Door: owner PIN set, setup never answered, nothing saved, locked file | **DOOR OPEN** | old PIN `1357` → Home in **0.948 s** without typing `2468` | On relaunch the old-file PIN page came first (**not** the owner PIN page): “This older data is locked.” / “Old PIN”. The owner lock and frame were absent. Typing only old PIN `1357` opened Home; the owner PIN page never appeared. Home showed `Legacy Fixture Taxpayer 111-111-114-00000`, both older taxpayers in the glance list, **“Restored 4 items.”**, and the bottom-left account label **“Local account / This computer”**. |

## Evidence map

- `row1-open/` — extended unlocked-row run: owner lock, offer, Add, immediate Home, profile picker, library/back Home, restart Home, gpui-agent reports and receipts.
- `row2-locked/` — locked-row run through owner PIN and old PIN.
- `row3-none/` — no-pending row.
- `row4-door/` — no-setup door reproduction.
- `harness/` — proof-only recipes, suites, watcher and orchestration scripts.
- `524-windows-desktop-redacted.mp4` — one recording of the four rows, with credential-entry regions redacted.
- `524-windows-desktop.mp4.json` — recording metadata.

Key row-1 screenshots:

- `row1-open/04-legacy524-open-inspect/relaunch-part-2-shots/010-profile-picker.png` — picker before restart: no older taxpayers to open.
- `row1-open/04-legacy524-open-inspect/relaunch-part-2-shots/015-home-after-return.png` — Home after library/back: still only A in the glance list.
- `row1-open/04-legacy524-open-inspect/relaunch-part-3-shots/003-home-after-restart.png` — after restart: both older rows present.

Key row-4 screenshots:

- `row4-door/02-legacy524-door/relaunch-part-2-shots/001-legacy-first.png` — old-file PIN page first.
- `row4-door/02-legacy524-door/relaunch-part-2-shots/006-home-without-owner-pin.png` — Home reached without owner PIN.
