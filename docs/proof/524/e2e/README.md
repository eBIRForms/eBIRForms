# Driven released-v0.2.0 lock proof

`run.log`/`report.md` record the passing gpui-agent macOS run of `legacy-v020-lock` with the app, sibling kit, runtime and nsh tool all using the proven 0.6.1 secure-field commit `88cc9f247`. The planted database is the committed invented-data database produced by the released v0.2.0 macOS app.

The flow is mock-sign-in, old-PIN legacy unlock, first-device owner-PIN setup, owner-PIN unlock, then `frame` and `home-tile-drafts`. `before-locked.png` and `after-home.png` are frames from `full.mp4`; `legacy-v020-unlock.gif` is the short flow.

Computer-login note: `legacy-v020-computer` reaches the real macOS `LAContext` route only with `EBIR_TEST_OS_LOGIN=1`. A successful proof cannot be completed by this unattended machine without typing the machine's real password, which the conductor explicitly forbids; no password was typed or recorded.
