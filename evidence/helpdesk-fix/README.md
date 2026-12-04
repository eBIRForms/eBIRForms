# Windows proof: help-desk admin after claim

Exact app tree: `5efbd4e3f19c6dac97f4835ef2150057d77b6ffc` (`6c7d70121` + `ab8ad65bf` + `5efbd4e3f`). Windows real-app runs used mock accounts without the auth bypass, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, and `BUWIZ_NO_KEYCHAIN=1`. Nothing went to the production relay or real BIR.

Static/test gates with all four safety variables and the auth bypass on:
- `cargo test -p bir-app-api --lib`: 1370 passed / 0 failed / 7 ignored.
- `cargo test --locked --workspace --no-fail-fast`: 5174 passed / 0 failed / 29 ignored.
- `cargo fmt --all -- --check`: pass.
- `cargo clippy --locked --workspace -- -D warnings`: pass.
- `python -m unittest discover -s scripts/tests`: 1142 run, OK, 123 skipped.
- Recipe checks for all driven suites: 0 problems.
- Screen tests (`nsh/shell`, `nsh/screens/auth`, `nsh/screens/settings`): 78/78 files, 610 tests passed / 0 failed. The prior 98-file/923-test count also included 20 `nsh/ui` files; this order did not.

Real-app matrix, three runs each:
- `legacy-unlock-one-pin`: 4/4 pass each run. This local proof chain includes the branch's upgrade/relaunch recipe plus a Windows-only proof tail that opens Home as `Help desk admin`, opens the Settings Security card, creates invented taxpayer `00012345300000`, and returns Home.
- `legacy-v020-lock`: 2/2 pass each run.
- `client-handoff`: 10/10 pass each run.
- `owner-return-handoff`: 9/9 pass each run, using the established local Windows selector variants.
- `lock-quit-reopen-mock`: 2/2 pass each run.
- `second-account`: 10/10 pass each run.

Harness-only retries are not counted: one first launch timed out while compiling, and two taxpayer-proof attempts used TINs the form correctly refused for the official check digit. No product failure was observed.

Before capture on `6c7d70121` was not built here; another Windows machine was already capturing the before row.
