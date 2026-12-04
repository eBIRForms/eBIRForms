# Windows exact-tree proof, part B

Exact source commit `c5c5592b71d15e7e0bd9b4966eb9a6e6e88cd341`; tree `f61ed5fb59e5a2373fc529a1bea00937caa38949`; no local source edits. Built in `C:\nextbatch1120-target` with pinned `nsh 0.6.1 (88cc9f2)`.

Environment: gpui-agent on Windows, `--accounts mock`, loopback mock account server, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; `BIR_AUTH_BYPASS` and `BIR_SFTP_LIVE` absent. The two 527 suites used `--allow-send` only against the loopback mock relay (`--no-forward`).

| suite | passes of 3 | rows passing in each run |
|---|---:|---|
| lock-quit-reopen-mock | 3/3 | 2/2, 2/2, 2/2 |
| second-account | 3/3 | 10/10, 10/10, 10/10 |
| sign-out-mock | 3/3 | 2/2, 2/2, 2/2 |
| legacy-unlock-one-pin | 3/3 | 2/2, 2/2, 2/2 |
| 527-server-ended-gate | 3/3 | 12/12, 12/12, 12/12 |
| 527-server-ended-positive | 3/3 | 9/9, 9/9, 9/9 |

No failing step and no batch-only failure. The lock quit menu flake did not occur (0/3); `$quit_key` resolved as `#80`, `#86`, `#80`, never `#63`.

`windows-account-proof.mp4` is the annotated Windows screen recording of the second-account flow. Suite folders preserve reports, receipts, run logs, screenshots, and mock-relay evidence for every run.
