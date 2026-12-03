# Issue #572 review-account refusal proof

## Where the refusal lives

Both halves are needed. The production relay/account service, outside this repository, must enforce the review account's `403 account_practice` answer. The app side belongs in this repository and is fail-closed: every practice guard of main remains in force, and the worker makes the dry-run decision before sealing or opening a transport.

When `practice_account()` is true the worker generates the plain XML needed for ticket metadata, takes the refusal path, and never encrypts, opens an SFTP/relay session, simulates success or posts `/api/v2/submissions`. The only network ask is `POST /api/tickets`, made only when a signed-in relay client exists. The app uses the server's sentence only for exactly `403 account_practice`; a granted ticket, any other answer, an error or silence falls back to the app's own practice sentence. `RelaySession::store` remains a belt-and-braces refusal if a routing mistake ever reaches `Route::Buwiz`.

Production requirement: for a bearer account with `practice=true`, `POST /api/tickets` must return `403 {"error":{"code":"account_practice","message":"This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR."}}` before issuing a ticket. No sealed submission may be accepted or forwarded to the BIR.

## Driven macOS proof

Evidence merge: implementation `9901386eed10baf78462973cf388a43791ad3721` plus dependency commits `6b962e2e2` and `d4b55dc1f`, merge `bfaaf1290d9af361af1ddf92230c225341135e6b`; sibling kit/tool `88cc9f247be48ced75e5146843efcff13b8dcb67`. Command: `python3 scripts/e2e macos review-account-refusal --accounts mock --allow-send`, with no-keychain, test-environment and dry-run pins and scratch rooms.

Result: **2 recipes passed**. The mock loopback log has exactly **1 `POST /api/tickets`**, answered `account_practice`, and **0 `POST /api/v2/submissions`**. The suite declares those counts in `mock_counts` and the runner fails the run if they differ; the ticket ask is the server-refusal path, not the app-only fallback, and the mock log shows `POST /api/devices` before it. The app log shows the queued `0619E` worker attempt and refusal; `macos-after.png` shows the visible sentence. Receipts, the full runner report and the mock log are beside this file. Media: `macos-flow.gif` here; full MP4 and hosted before/after images are on branch `proof-media/883`, commit `ba7ea22da7673bc4c3c298d9cf1806c0b7ebd9a4`.

## Worker diagnosis

- Sign-in `commit` starts the worker through `ensure_worker` and immediately wakes it after the room is open.
- The Queue verb persists through `save_queued_queueable` and calls `wake_submission_worker`.
- Practice/dry-run does not skip the queue tick.
- `0619E` dispatches through `process_queued_by_kind` into `process_queued_queueable`.
- Main does not have a dead worker in mock mode.

The independent zero-ticket run at `508609a2` had two distinct causes. The original fixture raw-updated only the outer SQL row to `Queued` while the serialized typed lifecycle stayed `Draft`; the worker correctly declined that malformed row through `queue_generation`. The fixture now stores a coherent typed draft. After that was corrected, this macOS run still saw no ticket because `nsh-run-agent`'s dotenv guard stripped the runner-pinned `BUWIZ_RELAY_SEND`/`BUWIZ_TRUST_KEYS` before launch, so `submitter()` failed before HTTP with the development trust-list error. The recipe harness now keeps those two names only for the runner's mock-relay mode; the final driven run proves ticket 1 / submission 0.

## Unit and static proof

Focused worker and relay tests are green, including: one loopback ticket POST, exact server sentence, zero submission posts; and a mock that wrongly grants the practice ticket still sees zero submissions. `scripts.tests.test_e2e.SafetyTests` and `AccountsMockTests`: 106 passed. `just e2e check review-account-refusal --accounts mock`: 2 recipes, 6 files, 0 problems.

No production relay or real BIR was contacted.
