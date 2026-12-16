# Windows Upgrade Proof: v1.0.1 (eBIRForms) to v1.0.2 (Buwiz Forms)

- **Machine**: Windows Server 2022 (`x86_64`)
- **v1.0.1 source**: GitHub release `v1.0.1` (`eBIRForms-Windows-x64-1.0.1-Setup.exe`, SHA-256 `8ebdd40c21127afafe424129b6d14d535e8e1221b2e997df8fddeeb9911c9c36`, verified against `SHA256SUMS-windows-x64.txt`)
- **v1.0.2 source**: branch `test/all/batch-1266-1293-1291` (`a0ecc85fdfe70869df1429d73085e78f8a1c60f9`), packaged via `nsh package --target windows` + `scripts/package_nsh_windows.ps1` (unsigned)
- **App launch env**: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1` with scratch DB `BIR_DATABASE_PATH=C:\Users\Administrator\BuwizNsh\agents\upgrade-1.0.2.db`

## Checks

| Check | Result | Exact Observed Output |
| --- | --- | --- |
| v1.0.1 SHA-256 checksum | PASS | `8ebdd40c21127afafe424129b6d14d535e8e1221b2e997df8fddeeb9911c9c36` matches `SHA256SUMS-windows-x64.txt` |
| v1.0.1 test data creation | PASS | Profile `UPGRADE TEST` (`000-000-018-00000`; `000-000-000` rejected with `TIN 000-000-000 is reserved for the help desk admin.`), `2551Q Q4 2026` draft (`Amended=Yes`, `Sheets=2`, `PT010 125,000.00 @ 3.0% = 3,750.00`), `Compact form sections = ON`, 4-digit PIN lock set |
| v1.0.2 build & package | PASS | Built `eBIRForms-Windows-x64-1.0.2-Setup.exe`, `.msi`, and updater `.zip` from `a0ecc85fdfe70869df1429d73085e78f8a1c60f9` |
| Single installed app after upgrade | PASS | Only 1 registry entry: `HKCU\...\Uninstall\dev.goldcoders.bir_is1` — `DisplayName: Buwiz Forms`, `DisplayVersion: 1.0.2`, `Publisher: (empty)`; no `eBIRForms` entry in Apps & features |
| Start Menu entry after upgrade | PASS | Only `Buwiz Forms.lnk` (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Buwiz Forms.lnk`); old `eBIRForms.lnk` removed |
| Title & version after upgrade | PASS | Menu title `Buwiz Forms`; About dialog `About Buwiz Forms / Version 1.0.2 / © 2026 Goldcoders Corp` |
| Retained profile, draft & setting | PASS | `UPGRADE TEST 000-000-018-00000`, `2551Q Q4 2026` draft (`PT010 125,000.00 · 3.0 · 3,750.00`, `Amended=Yes`, `Sheets=2`), and `Compact form sections = ON` all preserved |
| PIN / lock state after upgrade | PASS | Prompts `Unlock Buwiz Forms` for existing 4-digit PIN (matches v1.0.1 `Unlock eBIRForms`) and unlocks cleanly |
| Print preview after upgrade | PASS | Opens `BIR Form 2551Q · Q4 2026` showing `UPGRADE TEST`, `000-000-018-00000`, `3,750.00` |
| Quit & relaunch check | PASS | Relaunch prompts PIN, unlocks to `Buwiz Forms` with `UPGRADE TEST` and `2551Q Q4 2026` draft intact |
| Fresh install of v1.0.2 (clean state) | PASS | Default install dir `%LOCALAPPDATA%\Programs\Buwiz Forms\`, registry `Buwiz Forms` `1.0.2` (`dev.goldcoders.bir_is1`), first launch renders `Buwiz Forms` welcome screen; backed-up data restored afterward |

## Paths Before and After

| Item | v1.0.1 (Before) | v1.0.2 (In-Place Upgrade) | v1.0.2 (Fresh Install) |
| --- | --- | --- | --- |
| Uninstall key | `HKCU\...\Uninstall\dev.goldcoders.bir_is1` | `HKCU\...\Uninstall\dev.goldcoders.bir_is1` | `HKCU\...\Uninstall\dev.goldcoders.bir_is1` |
| Install folder | `%LOCALAPPDATA%\Programs\eBIRForms\` | `%LOCALAPPDATA%\Programs\eBIRForms\` | `%LOCALAPPDATA%\Programs\Buwiz Forms\` |
| Start Menu | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\eBIRForms.lnk` | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Buwiz Forms.lnk` | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Buwiz Forms.lnk` |
| Local data dir | `%LOCALAPPDATA%\dev.goldcoders.bir\` | `%LOCALAPPDATA%\dev.goldcoders.bir\` | `%LOCALAPPDATA%\dev.goldcoders.bir\` |
| Roaming settings | `%APPDATA%\dev.goldcoders.bir\storage.json` | `%APPDATA%\dev.goldcoders.bir\storage.json` | `%APPDATA%\dev.goldcoders.bir\storage.json` |
| Scratch DB used | `C:\Users\Administrator\BuwizNsh\agents\upgrade-1.0.2.db` | `C:\Users\Administrator\BuwizNsh\agents\upgrade-1.0.2.db` | N/A (clean first launch) |

## Evidence Files

- `upgrade-1.0.1-to-1.0.2.mp4` — `ffmpeg -f gdigrab` recording (1m 50s) of the in-place upgrade, launch, PIN unlock, and retained data
- `01-v1.0.1-apps-and-features.png` .. `07-v1.0.1-pin-lock.png` — v1.0.1 before-upgrade state
- `08-v1.0.2-apps-and-features.png` .. `15-v1.0.2-relaunch.png` — v1.0.2 after-upgrade state, print preview, settings, and relaunch
- `16-v1.0.2-fresh-install-dir.png`, `17-v1.0.2-fresh-first-launch.png` — v1.0.2 fresh install on clean state
