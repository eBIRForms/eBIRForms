# Exact-main fb6a129d iPhone switcher check

Tree: `fb6a129dfb452a733f17d2301499e90e422bb8a4` (`origin/main`). iPhone 17 Pro Max simulator, iOS 27.0.

`just e2e ios switcher-cover-confirm --accounts mock --allow-send` passed 5/5 with the loopback mock account server, scratch device/database, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, and `BIR_SFTP_DRY_RUN=1`. The gpui-agent recipe stopped with `Queue this return?` open over the invented 2551Q draft (`precondition-queue-confirm.png`). Simulator Device > App Switcher was then opened once and `switcher-full.png` was captured.

The NshDev card shows the white privacy cover with the Buwiz Forms logo. No form fields, TIN, amount, or Queue sheet content appears. `switcher-card.png` is a crop of the same capture, not a separate run.

Build provenance: app `fb6a129d`, NSH `88cc9f24`, tool `nsh 0.6.1 (88cc9f2)`, gpui-agent-cli 0.5.0. Cargo rewrote one missing `rusqlite` dependency edge in `nsh/Cargo.lock`; the locked package versions and app sources were unchanged.
