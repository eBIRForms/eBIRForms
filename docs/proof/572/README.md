# Issue #572 review-account refusal proof

## Where the refusal lives

The app side belongs in this repository and is implemented here: `crates/bir-core/src/transport.rs` no longer turns a practice account into a client-side dry run or blocks the Buwiz route, `crates/bir-core/src/relay.rs` no longer treats practice-account device registration as a special non-client case, and the loopback mock in `crates/bir-core/src/mock_account.rs` answers `POST /api/tickets` for that account with `403 account_practice`.

The production enforcement still belongs to the production relay/account service, outside this repository. The required production answer is exactly the contract the client already decodes: `403` with `error.code = "account_practice"` and `error.message = "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR."` Because the refusal happens at the ticket endpoint, the client never seals or posts `/api/v2/submissions`; nothing reaches the BIR.

## Red-first and green proof

Red first at the main behavior, the new practice-routing tests failed because `practice_account()` forced a dry run and blocked `Route::Buwiz`. After the fix:

```text
cargo test --locked -p bir-core --features mock-account practice_account --lib
7 passed, 0 failed
```

The key integration test is `relay::tests::a_practice_accounts_send_is_refused_by_the_server_before_a_submission`: against the in-memory loopback mock it observes one `POST /api/tickets`, the exact `account_practice` refusal sentence, and zero `POST /api/v2/submissions` calls.

`legacy_claim::fixture` tests: 5 passed, 0 failed. `scripts.tests.test_e2e`: 233 passed, 2 skipped. `just e2e check review-account-refusal --accounts mock`: 2 recipes, 6 files, 0 problems. `just nsh-check` and `just nsh-build` pass with only the six pre-existing os_login warnings. `FormPageQueued.test.tsx --filter practice-account`: 1 passed.

## UI proof status

`nsh/screens/form/FormPageQueued.test.tsx` proves the practice refusal is displayed plainly in `fp-send-notice-text` without the generic account-fix sentence.

The real macOS gpui-agent suite is `agent-recipes/e2e/review-account-refusal.json`. At the audited base it cannot yet reach the behavior because issue #871 still refuses the first sign-in as a client before the email code page. The blocking screenshot is `sign-in-blocked-871.png`; the runner report is `e2e-report.md`. This is a sign-in-blocker capture, not evidence of the fixed refusal flow, so no passing GIF/MP4 exists yet. Re-run after the #871 fix lands:

```sh
env -u BIR_AUTH_BYPASS BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 \
  just e2e macos review-account-refusal --accounts mock --allow-send
```

The suite uses only loopback: the runner itself pins `BUWIZ_RELAY_SEND=1` and the mock trust key for this one suite, starts the mock with `--practice account-review@example.com`, plants an invented scratch room, and requires `--allow-send` because the queued fixture really exercises the loopback relay path.
