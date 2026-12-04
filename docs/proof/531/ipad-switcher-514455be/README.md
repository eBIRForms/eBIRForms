# #531 iPad app-switcher privacy-cover proof

Exact app commit: `514455be0b538a5560bcd8aa9ee8ed403d5dbed9`.
Device: `proof988-iPad` (`9540AAA7-8127-4A9E-A5C6-4274C763415E`, iOS 26.5), recorded in `ipad-booted-simulator.txt`.

Mock accounts only; no `--allow-send`; nothing was sent to the production account server, relay or BIR. gpui-agent-cli 0.5.0 drove the app through mock sign-in, taxpayer setup, a filled 2551Q and the native print preview. `runner-report.md` and `runner-run.log` record those passing setup recipes; `setup-print-preview-before-background.png` is the visible precondition.

Because the pinned iOS host does not expose `system.background`/`system.foreground` (hexuria/nsh-gpui-agent#52), the Simulator's own Device > Home and Device > App Switcher commands performed the OS transition. Three app-switcher captures were then taken in light appearance and three in dark appearance. Every capture shows the white Buwiz Forms logo cover rather than the form/print preview.

`switcher-cover.mp4` records the live transition. `sheets/` holds the three-capture contact sheets, `cards/` the card crops, and `full/` the uncropped Simulator screenshots. The capture runner was interrupted after the external captures; the final artificial hold recipe is not a product result.
