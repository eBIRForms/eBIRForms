# #530 first sign-in and owner-lock proof

Mock-account mode only; invented account and PIN. `macos-03-code-redacted.png` is redacted because even a mock sign-in code is never shown.

- `macos-01-start.png` through `macos-05-home.png`: macOS first sign-in: email, code, Set PIN, Home.
- `macos-06-owner-lock-after-restart.png`: macOS lock page with masked account, PIN boxes, Forgot PIN? and Not you? Sign out.
- `iphone-home.png`: iPhone first sign-in reaching Home.
- `first-signin-proof.json`: the gpui-agent recipe used for the macOS run.
- `macos-07-lock-app-cloud-gate.png`: regression evidence at ed27e351 — choosing Lock app from Home still lands on the cloud sign-in gate rather than the owner lock page.

## Merged-head runtime check (b6d73142, 2026-12-02)

`merged-head-first-signin-*` reruns the empty-scratch-device mock sign-in. Email, code and Set PIN were reached, but after Done the app stayed blank instead of Home (`merged-head-first-signin-05-blank-after-done-fail.png`): the empty room had no legacy access mode, while the shipped first-run/chrome gate still required one. After manually marking only the scratch room `access_mode=helpdesk`, restart/unlock reached Home, isolating the failure to that gate. `merged-head-lock-pass.png` then shows the visible Lock app action ending on the owner PIN lock page, not the cloud gate. Receipts: `merged-head-first-signin-receipt.json`, `merged-head-lock-pass-receipt.json`.

## Fixed runtime pass (2026-12-02)

`fixed-first-signin-*` reruns the same pure empty-scratch-device mock sign-in against the working tree containing the first-owner-pin room-setup fix. No fixture, restart or sqlite workaround was used. The flow reached Home (`fixed-first-signin-05-home.png`); the scratch room then contained `access_mode=helpdesk`, `client_handoff=0` and `client_handoff_migrated=1`. From that same unlocked Home, the visible Lock app action produced the owner PIN lock page (`fixed-lock-pass.png`), not the cloud gate. Receipts: `fixed-first-signin-receipt.json`, `fixed-lock-pass-receipt.json`.

## Final-head runtime check (a7a700a5, 2026-12-02)

`a7a700-first-signin-*` reruns the pure empty-scratch-device mock sign-in at commit a7a700a5998da7bb13007f757e6662c59a13d963. Email, code and Set PIN were reached and the PIN was stored, but Home was not reached: the surface stayed blank and the room still had no `access_mode` (`a7a700-first-signin-05-blank-after-done-fail.png`). Lock app was therefore proven separately on the existing setup-complete scratch room `macos-device10`: it produced the owner PIN lock page, not the cloud gate (`a7a700-lock-pass.png`). Receipts: `a7a700-first-signin-receipt.json`, `a7a700-lock-pass-receipt.json`.
