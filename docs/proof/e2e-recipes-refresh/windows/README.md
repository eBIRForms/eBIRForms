driver: gpui-agent-cli 0.5.0

Windows real-window smoke proof for head commit `7d9b3107902ba625022fe59f5d3c1f03991d4bf9` (`7d9b3107`).

Command: `just e2e windows smoke --allow-send`

Environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; no `BIR_SFTP_LIVE`, no outer database override, scratch test database, demo taxpayer. Build target: the job-isolated Cargo target `target-pr507-proof`; provenance in the run log is `build: app 7d9b3107, nsh 8c78cfd6 beside it, tool nsh 0.6.1`.

Result: exit code 1 because `sign-out` is the suite's documented Windows fresh-database known gap. The other 11 recipes passed.

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | setup-start | pass | 1390 |
| 2 | sign-up | pass | 8657 |
| 3 | tax-year | pass | 4425 |
| 4 | navigate | pass | 9839 |
| 5 | open-2551q | pass | 9603 |
| 6 | money-boxes | pass | 17883 |
| 7 | sheet-press | pass | 11795 |
| 8 | delete-row | pass | 11895 |
| 9 | queue-send | pass | 24821 |
| 10 | queue | pass | 16342 |
| 11 | birth-date | pass | 4052 |
| 12 | sign-out | known gap | 11178 |

Queue-send proof: `queue-send-receipt.json` has 26/26 steps ok. Its final synchronization was the exact submitted-dry-run wait `wait_until fp-status --name 'Dry run · read-only'`; `queue-send-end-state.png` shows the read-only dry-run chip and “Dry run Nov 29, 2026, not sent to BIR. Nothing here can be changed.” The transient toast in the screenshot still says “Queued for background submission,” but the post-worker form state is submitted dry run and read-only.

Evidence:
- `report.md` and `report.json`: complete ordered suite result.
- `queue-send-receipt.json`: queue-send step receipt.
- `queue-send-before-queue.png`: queue-send state around the scripted Queue press.
- `queue-send-end-state.png`: final queue-send state after the submitted-dry-run wait.
