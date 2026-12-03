# #1038 legacy-fixture recipe proof

macOS, mock accounts, dry-run transport, app commit `9a18d1c6`, pinned NSH 0.6.1 (`88cc9f2`).

- `lock-forgot-mock`: 2/2 pass; sign-in 5,321 ms, lock-forgot 1,346 ms.
- `lock-no-biometric`: 2/2 pass; sign-in 5,418 ms, lock-no-biometric 1,081 ms.

Both suites plant the legacy fixture, launch the rooms-mode app, and prove the post-migration owner-lock paths. Receipts and reports are beside this README; the short flow GIF and full files are on `proof-media/1040`.
