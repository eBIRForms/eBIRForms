# Windows proof: #1120 on batch10 exact recipe head

Head `c5c5592b71d15e7e0bd9b4966eb9a6e6e88cd341`; tree `f61ed5fb59e5a2373fc529a1bea00937caa38949`. The build was kept from `b5158a7620` as ordered; `git diff b5158a7620 c5c5592b` touches only the two iPhone owner-proof recipe files, with zero Rust/Windows-file differences. All runs here used mock accounts, no auth bypass, `EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`. No Windows session lock or firewall-profile change.

## Suite passes
- `lock-forgot-mock`: 3/3 passes; run 1 3/3 recipes; run 2 3/3 recipes; run 3 3/3 recipes
- `windows-hello-no-hardware`: 3/3 passes; run 1 4/4 recipes; run 2 4/4 recipes; run 3 4/4 recipes
- `nsh530-one-account-a`: 3/3 passes; run 1 2/2 recipes; run 2 2/2 recipes; run 3 2/2 recipes
- `nsh530-one-account-b`: 3/3 passes; run 1 2/2 recipes; run 2 2/2 recipes; run 3 2/2 recipes
- `lock-no-biometric`: 3/3 passes; run 1 2/2 recipes; run 2 2/2 recipes; run 3 2/2 recipes

## Forgot PIN by hand (gpui-driven, once each)
- Happy path: PASS. The mock-mail code opened Set PIN, the new PIN reached Home; after locking again the old PIN showed `Wrong PIN.` and the new PIN opened Home.
- Wrong code five times: PASS. The first wrong-code sentence was `That reset code is not right.`; after the fifth wrong code the sentence was `Too many wrong codes. Ask for a new reset code.`
- Quit on the code page and reopen: PASS. The app relaunched to the owner lock page, the code panel was not restored, and the owner PIN opened Home.
- Reset mail line observed: `We sent a 6-digit reset code to ac•••@example.com`.

No failing step or other on-screen error appeared in the final proof runs.
