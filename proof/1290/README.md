# Windows Inno upgrade proof for PR #1290

Tested the local test-only 1.0.2 fixture `0df8dd5ca5599ef9b2d5a257efb23146df019f7c`, built from PR head `931e8dc43ff03d5b87b7c6727f57ba9d0bdefdec` plus the repository's `scripts/set_release_version.py 1.0.2` bump. The fixture commit was never pushed. NSH pin: `901ad805c25074359b7b6566e8bb9232aa72794f`. The 1.0.1 baseline was the signed release Setup whose SHA256 is `8ebdd40c21127afafe424129b6d14d535e8e1221b2e997df8fddeeb9911c9c36`; the baseline was installed with its optional desktop-icon task so both legacy locations were exercised.

Every app launch used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, and `BIR_SFTP_DRY_RUN=1` with a scratch database; `BIR_SFTP_LIVE` was never set.

## Result

| check | result | evidence |
|---|---|---|
| one Apps & Features entry | PASS | `[{'hive': 'HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\dev.goldcoders.bir_is1', 'PSChildName': 'dev.goldcoders.bir_is1', 'DisplayName': 'Buwiz Forms', 'DisplayVersion': '1.0.2', 'InstallLocation': 'C:\\Users\\Administrator\\AppData\\Local\\Programs\\eBIRForms\\', 'UninstallString': '"C:\\Users\\Administrator\\AppData\\Local\\Programs\\eBIRForms\\unins000.exe"'}]` |
| same install folder | PASS | `['C:\\Users\\Administrator\\AppData\\Local\\Programs\\eBIRForms']` |
| Start menu has only Buwiz Forms.lnk | PASS | `['Buwiz Forms.lnk']` |
| legacy Start-menu shortcut removed | PASS | remaining legacy paths: `[]` |
| legacy desktop shortcut removed | PASS | desktop shortcuts after upgrade: `['Buwiz Forms.lnk']` |
| mock data kept | PASS | `{'integrity': 'ok', 'kept': True, 'marker': [['inno-v101-shortcut-fixture']], 'profile': [['12345678800000', 'Upgrade Test Taxpayer']]}` |
| upgraded app launches | PASS | title `Buwiz Forms`, close `graceful`, exit `0` |
| installed exe is the packaged exe | PASS | `{'installed': 'ED3BCC38BB0C765E6E5F86F07F84B02CD51A43C236AE1E782C59E93E0CD4FCA2', 'package': 'ED3BCC38BB0C765E6E5F86F07F84B02CD51A43C236AE1E782C59E93E0CD4FCA2'}` |
| MSI behavior unchanged | PASS | `packaging/windows/nsh.wxs` is untouched by the PR; the rebuilt MSI is still `Buwiz Forms` 1.0.2 with the same UpgradeCode, and its Upgrade rows are byte-identical to the prior 1.0.2 fixture (recorded in `upgrade-report.json`) |

## Screens

- [Apps & Features before](appsfeatures-before-inno-pr.png)
- [Start menu before](startmenu-before-inno-pr.png)
- [Apps & Features after](appsfeatures-after-inno-pr.png)
- [Start menu after](startmenu-after-inno-pr.png)

## Artifact hashes

- `eBIRForms-1.0.2-windows-x86_64.zip` `bcedfcf471426293f210645a3e8ff27e4ed264c83ef0697bae4b898e31682e2a`
- `eBIRForms-Windows-x64-1.0.2-Setup.exe` `23550850c83bce3f254597dc2665365fe4be70883f607651a278b381a6d827bf`
- `eBIRForms-Windows-x64-1.0.2.msi` `180b7466332c1eb8c07b2b81b54419715f829bf0815a1b449cbbff096e2c5f3b`

Machine-readable detail: [upgrade-report.json](upgrade-report.json).
