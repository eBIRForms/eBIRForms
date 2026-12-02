# #530 first sign-in and owner-lock proof

Mock-account mode only; invented account and PIN. `macos-03-code-redacted.png` is redacted because even a mock sign-in code is never shown.

- `macos-01-start.png` through `macos-05-home.png`: macOS first sign-in: email, code, Set PIN, Home.
- `macos-06-owner-lock-after-restart.png`: macOS lock page with masked account, PIN boxes, Forgot PIN? and Not you? Sign out.
- `iphone-home.png`: iPhone first sign-in reaching Home.
- `first-signin-proof.json`: the gpui-agent recipe used for the macOS run.
- `macos-07-lock-app-cloud-gate.png`: regression evidence at ed27e351 — choosing Lock app from Home still lands on the cloud sign-in gate rather than the owner lock page.
