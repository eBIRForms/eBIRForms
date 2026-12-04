# #531 iPhone/iPad background lock and switcher cover at main 26455b3b

Tree: `26455b3bb8f93e58a3b21732ccd72f70c9c1532d` (`origin/main`).
Devices: iPhone 17 Pro Max 570 and iPad A16 531, both iOS 27.0 simulators.
Accounts/data: loopback mock account server, scratch device/database, invented taxpayer values only.
Safety: `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; nothing reached the production account server, relay, or BIR. The switcher suite used `--allow-send` only because its Queue-confirmation precondition requires it; sending remained loopback/dry-run.

## Background -> lock proof

Command per device:

```sh
just e2e ios lock-background-ios-suite --accounts mock --record
```

Both devices passed 7/7: `sign-in-mock-fresh`, `setup-start`, `sign-up`, `tax-year`, `open-2551q`, `lock-background-ios`, `lock-background-ios-reopen`. The visible assertions included the owner PIN page first, no form before PIN, the same account Home after PIN, and the saved 2551Q reopened through Filings.

The pinned iOS host does not implement `system.background`/`system.foreground` (hexuria/nsh-gpui-agent#52). As the suite itself states, the runner performs those real simulator transitions through simctl between gpui-agent slices; foregrounding uses the same agent launch path after stopping the prior process. Every visible assertion and PIN entry is recipe-driven through gpui-agent.

## Switcher-cover proof

Command per device:

```sh
just e2e ios switcher-cover-confirm --accounts mock --allow-send --record
```

Both devices passed 5/5. The recipe stopped with `Queue this return?` open over the invented 2551Q draft; Simulator Device > App Switcher was opened once and `switcher.png` was captured. Both NshDev cards show the white Buwiz Forms logo cover, not the form, TIN, amounts, or Queue sheet.

`lock-background.mp4` is the gpui-agent recipe recording. `switcher.mp4` records the setup recipe while the external App Switcher capture is made. The reports beside them are the runner's exact row tables.

Build provenance: app `26455b3b`, NSH `88cc9f24`, tool `nsh 0.6.1 (88cc9f2)`, gpui-agent-cli 0.5.0. Cargo rewrote one missing `rusqlite` dependency edge in `nsh/Cargo.lock` during the first build; app sources and locked package versions were unchanged.
