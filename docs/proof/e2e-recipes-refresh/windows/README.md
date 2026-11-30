driver: gpui-agent-cli 0.5.0

Windows real-window smoke proof for head commit `40b737b49e1468272d0d7dce6419104d0a98d579` (`40b737b4`).

Commands: `just e2e windows smoke --allow-send` and `just e2e windows smoke`

Environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; no `BIR_SFTP_LIVE`, no outer database override, scratch test database, demo taxpayer. Build target: the job-isolated Cargo target `target-pr507-proof`; both reports name app commit `40b737b4` and database `test`.

Result: each command exited 1 only because `sign-out` is the suite's documented Windows fresh-database known gap. In the allow-send run, `queue-send` and `queue` both passed; `queue` used `queue-after-send-windows.wants`. In the no-send run, `queue-send` was skipped and `queue` passed; `queue` used `queue-windows.wants`.

## Allow-send table

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | setup-start | pass | 972 |
| 2 | sign-up | pass | 7353 |
| 3 | tax-year | pass | 4358 |
| 4 | navigate | pass | 9811 |
| 5 | open-2551q | pass | 9495 |
| 6 | money-boxes | pass | 17635 |
| 7 | sheet-press | pass | 11650 |
| 8 | delete-row | pass | 11716 |
| 9 | queue-send | pass | 25117 |
| 10 | queue | pass | 16020 |
| 11 | birth-date | pass | 3809 |
| 12 | sign-out | known gap | 11211 |

## No-send table

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | setup-start | pass | 678 |
| 2 | sign-up | pass | 7383 |
| 3 | tax-year | pass | 4628 |
| 4 | navigate | pass | 9674 |
| 5 | open-2551q | pass | 9569 |
| 6 | money-boxes | pass | 17542 |
| 7 | sheet-press | pass | 11519 |
| 8 | delete-row | pass | 11684 |
| 9 | queue-send | skipped (needs --allow-send) | 0 |
| 10 | queue | pass | 23242 |
| 11 | birth-date | pass | 3839 |
| 12 | sign-out | known gap | 11246 |

Queue-send proof: `queue-send-receipt.json` has 26/26 steps ok. Its final synchronization was the exact submitted-dry-run wait `wait_until fp-status --name 'Dry run · read-only'`; `queue-send-end-state.png` shows the read-only dry-run chip and “Dry run Nov 29, 2026, not sent to BIR. Nothing here can be changed.”

Queue proof: `queue-receipt.json` has 24/24 steps ok in the after-send variant and `no-send-queue-receipt.json` has 26/26 steps ok in the no-send variant. `queue-end-state.png` and `no-send-queue-end-state.png` both show “No problems found.” with Queue present but not pressed.

Evidence:
- `report.md` and `report.json`: complete ordered allow-send suite result.
- `no-send-report.md` and `no-send-report.json`: complete ordered no-send suite result.
- `queue-send-receipt.json`, `queue-receipt.json`, `no-send-queue-receipt.json`: step receipts.
- `queue-send-end-state.png`: final queue-send state after the submitted-dry-run wait.
- `queue-end-state.png`: final queue state in the allow-send run.
- `no-send-queue-end-state.png`: final queue state in the no-send run.
