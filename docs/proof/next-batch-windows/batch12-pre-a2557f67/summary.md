# Windows early-warning proof: batch12-pre a2557f67

Head `a2557f67a958f524c1fcc302a4547f782a6b07e7`, tree `63febc8c332a705c777837a0cbcf0c4e5a9d7168`.

Python: 1149 tests, 0 failures, 123 skipped.

Recipe checker: 50 suite files checked; one problem suite, `android-420.json` (2 Android-only `system.foreground` problems in `android-420-money-home.json`). No Windows recipe problem.

Rust corrected command (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 cargo test --workspace --no-fail-fast`): rc 0; 5192 passed, 0 failed, 29 ignored. Per crate: bir-app-api 1517/0/9, bir-cli 5/0/0, bir-core 2630/0/14, bir-host-shim 8/0/0, bir-mcp 52/0/0, bir-print 356/0/5, bir-rules 124/0/0, bir-rules-codegen 355/0/0, bir-rules-platform 4/0/0, bir-submit 141/0/1. An earlier run with bypass wrongly set to 0 was discarded as harness error.

Real app/gpui/mock/no bypass, once plus three repetitions: all green. lock-forgot-mock 4/4 runs (12/12 recipes); nsh530-one-account-a 4/4 (8/8); nsh530-one-account-b 4/4 (8/8); windows-hello-no-hardware 4/4 (16/16); lock-no-biometric 4/4 (8/8); legacy-unlock-one-pin 4/4 (8/8); legacy-v020-lock 4/4 (8/8); lock-quit-reopen-mock 4/4 (8/8); second-account 4/4 (40/40); sign-out-mock 4/4 (8/8); client-handoff 4/4 (40/40); owner-return-handoff 4/4 (36/36); sign-in-clear-race 4/4 (4/4). review-account-refusal exists for Windows and is send-gated; with controlled `--allow-send` against the loopback mock relay only, 4/4 runs (8/8 recipes). No startup, teardown, recipe, or app regression appeared.

Other account/lock suites do not exist for Windows here: accounts-927-second is Linux-variant only; lock-close-reopen-mock and lock-minimize-mock are macOS-specific (Windows minimize remains the known gpui gap); lock-linux and accounts-537-ios-walkthrough are platform-specific elsewhere.
