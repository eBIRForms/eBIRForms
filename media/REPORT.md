# PIN-reset lock-forgot-mock validation

Tree `/Users/devin/repos/buwiz-forms-job530reset`, branch `devin/530-pin-reset`, HEAD/base `26455b3bb8f93e58a3b21732ccd72f70c9c1532d`, uncommitted working tree unchanged by testing.

Exact commands:
- `just e2e macos lock-forgot-mock --accounts mock --out /Users/devin/job530reset-evidence/after/macos-recorded`
- `just e2e ios lock-forgot-mock --accounts mock --out /Users/devin/job530reset-evidence/after/ios`

Environment: mock loopback accounts, scratch DB/device state, no `BIR_AUTH_BYPASS`, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, `NSH_TOOLS=/Users/devin/BuwizNsh/tools-old-88cc`, `CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-job530reset`. No production server/address/BIR, no keychain, no Queue/Send/Submit.

Results:
- macOS recorded exact suite: **3 pass / 0 fail** — `sign-in-mock`, `lock-forgot-mock`, `pin-reset-mails`.
- iPhone 17 Pro Max simulator exact suite: **3 pass / 0 fail** — same three rows.
- Runner asserted both mock PIN-reset mails on both platforms: code mail and notice mail.

The driven flow shows lock page, reset-code boxes after Forgot PIN, wrong-code plain words (`That reset code is not right.`), old-PIN unlock path, acceptance of `$code_2`, Set PIN, setting `$owner_pin_reset`, and returning to frame. See `macos-flow-contact.png` and `ios-flow-contact.png`; individual PNGs are beside this report.

Recordings:
- `macos-lock-forgot.mp4`
- `ios-lock-forgot.mp4`

Notes: the first macOS attempt failed before app launch because the pre-existing target filled the disk. I preserved that log as `macos.log`/`macos/app.log`, deleted the rebuildable target directory, rebuilt cleanly, and then completed the passing recorded run. The final target directory was deleted after the iOS proof.
