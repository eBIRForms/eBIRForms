# Issue #572 review-account refusal proof

## Where the refusal lives

Both halves are needed. The production relay/account service, outside this repository, must enforce the review account's `403 account_practice` answer. The app side belongs in this repository and is implemented here as a fail-closed client: every practice guard of main remains in force (practice is a dry run over live flags and lab hosts, never the panel test server, and never `Route::Buwiz`), but a queued practice send may make one ticket-only ask so the server can answer its refusal.

The worker makes the dry-run decision before sealing or opening a transport: when `practice_account()` is true it generates the plain XML needed for the ticket metadata, then takes the refusal path and never encrypts, opens an SFTP/relay session, simulates a success or posts `/api/v2/submissions`. The ticket-only ask is `bir_submit::Submitter::ticket_probe`, made only when a signed-in relay client exists: it posts only the ticket metadata and XML hash to `POST /api/tickets`. `relay::practice_send_refusal` uses the server's sentence only when the answer is exactly `403 account_practice`; a granted ticket, any other answer, an error or silence falls back to the app's own sentence. `RelaySession::store` also refuses practice as a belt-and-braces guard if a routing mistake ever reaches `Route::Buwiz`.

The production requirement is: when the bearer account has `practice=true`, `POST /api/tickets` must return `403 {"error":{"code":"account_practice","message":"This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR."}}` before issuing a ticket. No sealed submission may be accepted or forwarded to the BIR.

## Red-first and green proof

The first implementation red-failed the reviewer's guard tests because it removed main's client-side practice guards. The bounded implementation restored those guards exactly and added the ticket-only proof. Focused result after merging `origin/main` (`871bdf34a`):

```text
cargo test -p bir-core --lib practice --features mock-account
10 passed, 0 failed
```

The two key integration proofs are:

- `relay::tests::a_practice_accounts_send_is_refused_by_the_server_before_a_submission`: one loopback `POST /api/tickets`, the exact server `account_practice` sentence, zero `POST /api/v2/submissions`;
- `relay::tests::a_granted_practice_ticket_still_seals_and_uploads_nothing`: a mock that wrongly grants the practice ticket still sees zero submission posts and the app's own practice sentence.

`scripts.tests.test_e2e`: 238 passed, 2 skipped. `just e2e check review-account-refusal --accounts mock`: 2 recipes, 6 files, 0 problems. `FormPageQueued.test.tsx --filter practice-account`: 1 passed in the earlier gate run.

## UI proof status

`nsh/screens/form/FormPageQueued.test.tsx` proves the practice refusal is displayed plainly in `fp-send-notice-text` without the generic account-fix sentence.

The real macOS gpui-agent suite is `agent-recipes/e2e/review-account-refusal.json`. The evidence run is made on this branch merged with `origin/main` plus the still-open dependency branches PR #873 (`58c84829`, first-owner-PIN navigation) and PR #882 (`6b962e2e`, kit pin `88cc9f247be48ced75e5146843efcff13b8dcb67` for secure-field focus), exactly as the conductor ordered for the local run. Those dependency merges are not part of this PR's pushed branch.

The suite uses only loopback: the runner itself pins `BUWIZ_RELAY_SEND=1` and the mock trust key for this one suite, starts the mock with `--practice account-review@example.com`, plants an invented scratch room, and requires `--allow-send` because the queued fixture exercises the ticket-only loopback path. Nothing is sent to the production relay or real BIR.
