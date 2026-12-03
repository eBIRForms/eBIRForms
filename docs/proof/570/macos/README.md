# macOS App Store screenshots for #570

Driver line: `just e2e macos store-shots-macos --accounts mock` with gpui-agent-cli 0.5.0.

The captures are native 1440x900 PNGs. The Mac App Store accepts 1440x900 screenshots; nothing is upscaled. The print preview is not captured: the pinned driver cannot target a second window.

Files:

- `01-sign-in.png` — the sign-in screen, kept from the unseeded sign-in capture.
- `02-home.png` — home for the invented taxpayer.
- `03-form-library.png` — the form library.
- `04-2551q-filled.png` — a 2551Q being filled with invented amounts.
- `05-2551q-totals.png` — the 2551Q totals part.
- `06-profile.png` — the taxpayer profile.
- `07-settings.png` — settings.
- `08-lock.png` — the owner lock page naming the invented account.

Not captured: print preview — the pinned driver cannot target a second window.

Seeding: the runner uses `--accounts mock`, starts only the loopback mock account server at `127.0.0.1:3008`, signs in the invented account through the mock `/auth/email/*` endpoints, writes the mock account state into a per-run scratch device, creates only the invented taxpayer Juana Santos (TIN 000-123-453-00000), selects 2551Q for 2026 through `profile.forms_set`, and uses the test-only `test.owner_pin_set` route with the runner's invented `$owner_pin` fixture to set and unlock the owner PIN before the visible recipes run. The lock capture is last: it uses the visible Lock app menu item, and no visible recipe types the PIN. No production account, relay, BIR service, real taxpayer data, store page, or Submit control is used.
