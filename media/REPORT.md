# #530 proof at origin/main fb6a129d

Worktree `/Users/devin/job530/app`, exact `fb6a129dfb452a733f17d2301499e90e422bb8a4`. No edits/commits/pushes. Commands used mock loopback accounts, scratch DB/device state, no keychain, dry-run SFTP.

Commands:
- macOS: `just e2e macos lock-forgot-mock --accounts mock --out /Users/devin/job530/evidence/macos`
- iPhone: `just e2e ios lock-forgot-mock --accounts mock --out /Users/devin/job530/evidence/ios`
Both used `NSH_TOOLS=/Users/devin/BuwizNsh/tools-old-88cc`, `CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-job530`, safety env `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1` and no `BIR_AUTH_BYPASS`.

## Runtime result

- macOS: exact existing suite passed **2/2**. Report/receipts/screenshots under `evidence/macos/`.
- iPhone 17 Pro Max simulator, iOS 26.5: exact existing suite passed **2/2**. Report/receipts/screenshots under `evidence/ios/`.

Key copied screenshots:
- `macos-lock-page.png` (`003-s3.png`), `macos-forgot-note.png` (`010-s10.png`)
- `ios-lock-page.png` (`slice-2-shots/002-s2.png`), `ios-forgot-note.png` (`slice-2-shots/007-s7.png`)

The recipe proves the lock page and the Forgot PIN fallback: masked account, PIN cells, `Forgot PIN?`, `Not you? Sign out`, then `PIN reset is not available yet. Try again later.` The `.wants` file itself says the account-server PIN-reset route is not live and ends at that sentence. The iOS wants file says a mock-account run cannot answer the real system owner-proof sheet, so the plain note is the correct driven expectation.

I did not capture separate screen recordings; the exact suite itself emits screenshots/receipts but no video. This is incomplete coverage versus the requested recordings.

## Code facts

- `nsh/screens/auth/LockPage.tsx:70-73`: Forgot calls `props.face.forgot()` and shows the note whenever the result is not verified or errors.
- `nsh/screens/auth/LockPage.tsx:113-117`: `Forgot PIN?`, fallback note text, and `Not you? Sign out`.
- `nsh/shell/app.ts:415-428`: Forgot first requires `ownerProofCanReset()` and then `proveOwnerForForgotPin()`; unavailable/unverified/error returns false, producing the fallback note.
- `crates/bir-app-api/src/owner_lock_module.rs:44-60`: a fresh email sign-in can be recorded as local owner-PIN-reset proof.
- `crates/bir-app-api/src/owner_lock_module.rs:95-109`: a nonmatching/absent proof refuses owner-PIN reset.
- `crates/bir-app-api/src/owner_lock_module.rs:750-751` and `863-864`: device-owner proof never unlocks the room or resets a PIN by itself.

## Conclusion for open boxes 3 and 6

Neither open box can be proved done at this main by the exact mock-account gpui-agent proof. What exists is a local device-owner/fresh-email-sign-in gated reset path and a tested fallback note. What is still absent/not live for these boxes is the account-server PIN-reset request/confirm route and any live end-to-end reset notification/email path; the mock server exposes email sign-in endpoints only, and the checked-in recipe explicitly documents that the account-server PIN-reset route is not live. Thus boxes depending on account-server PIN reset/notification remain open.

Cleanup: `/Users/devin/BuwizNsh/target-job530` deleted; scratch iPhone simulator erased/shut down. Free disk about 14 GiB.

## Recording rerun addendum

Reran the already-green exact suites solely for screen recordings:
- macOS recorded run: exact `lock-forgot-mock`, **2 pass / 0 fail**; video `macos-lock-forgot.mp4`.
- iPhone recorded run: exact `lock-forgot-mock`, **2 pass / 0 fail**; video `ios-lock-forgot.mp4`.
One earlier iOS recording attempt started after the first warm-cache run had already finished and is not evidence; the saved iOS video is from the immediate exact rerun.
