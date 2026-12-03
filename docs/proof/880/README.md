# Issue #880 Windows proof

Exact command at `ee19da6e958dc59865f334b386c782918a3ebfd7`:

```text
just e2e windows smoke --accounts mock
```

Environment: scratch rooms data, loopback mock account server, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; `BIR_AUTH_BYPASS` unset and `BIR_SFTP_LIVE` never set.

| # | recipe | result | ms | note |
|---:|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 5808 |  |
| 2 | setup-start | pass | 628 |  |
| 3 | sign-up | pass | 6942 |  |
| 4 | tax-year | pass | 4093 |  |
| 5 | navigate | pass | 8622 |  |
| 6 | open-2551q | pass | 9094 |  |
| 7 | money-boxes | pass | 16368 |  |
| 8 | sheet-press | pass | 10966 |  |
| 9 | delete-row | pass | 11574 |  |
| 10 | queue-send | skipped (needs `--allow-send`) | 0 | exact command has no `--allow-send` |
| 11 | queue | pass | 22346 |  |
| 12 | birth-date | pass | 3536 |  |
| 13 | sign-out | pass | 2882 | all 11 steps passed |

## Before and after

- `before-451-sign-out-refused.png`: the pre-fix Windows failure evidence from #451, with Settings → Account answering “A client cannot use this part” after sign-out was pressed.
- `key-screens/before-account-settings-clean.png`: the fixed build immediately before clicking Sign out.
- `key-screens/after-signin-gate-runner.png`: the fixed build after sign-out, back at the sign-in gate.
- `signout-before-after.png`: fixed-build before-click/after-gate composite.

## Media and receipts

- `windows-smoke-880.mp4`: full edited recording, 59.6 seconds.
- `windows-smoke-880.gif`: 9.0 second inline proof GIF.
- `report/report.md` and `report/report.json`: exact-run recipe table.
- `report/sign-out-receipt.json`: all sign-out steps passed, including `gate-start` and final `locked-screen`.
- `report/before-451-sign-out-failure-receipt.json`: pre-fix failing receipt carried forward from #451.

`queue-send` is intentionally skipped by the exact command because the command does not include `--allow-send`. Runner scratch cleanup hit the known Windows `WinError 32` SQLite deletion race after the app stopped; no app or runner process remained, and the scratch folder was removed manually.
