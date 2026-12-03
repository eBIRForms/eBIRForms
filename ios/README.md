# iPhone smoke media for #876 / #735

Exact command:

```sh
just e2e ios smoke --accounts mock --record
```

Run on the iPhone 18 Pro Max simulator, iOS 27.0, with the runner's loopback mock account server, scratch rooms data, no keychain and dry-run filing. No production sign-in, production relay, live SFTP, real BIR, or store Submit was used. The local app commit was `a0fba3935b3b019408dd57257fff535e4bae5d7a`: `origin/main` `7b426ced962a1e1217bdad2801213e9b813720d5` plus local-only merges of #876 `90861a4d4d3cf22530ca9c084b3a3be28eeca3c7` and #873 `58c84829f60dbf25362e77875a53ac96eb1452d8`. Kit `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; `nsh 0.6.1 (c47f05e)`; gpui-agent-cli 0.5.0.

`sign-in-mock-fresh.mp4` is the complete sign-in recipe recording, recompressed only so the six sign-in code boxes are covered while the mock code is typed. `sign-in-mock-fresh.gif` is the same flow at 1.35x speed: 9.83 s and under 1 MB. The PIN itself is already shown only as dots by the app.

The first attempt failed at `sign-in-mock-fresh` s3 with `no reply from 127.0.0.1:17421 within 8000 ms` immediately after an erase/reboot of the simulator. The exact command was rerun without changing the app or recipes; the sign-in passed in 12,624 ms. That first failure is therefore treated as a launch race, not as evidence about #872.

## Result table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 13702 |  |  |
| 2 | setup-start | pass | 2202 |  |  |
| 3 | sign-up | pass | 29115 |  |  |
| 4 | tax-year | pass | 15070 |  |  |
| 5 | navigate | pass | 3800 |  |  |
| 6 | open-2551q | pass | 3431 |  |  |
| 7 | money-boxes | pass | 17778 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12549 |  |  |
| 9 | delete-row | pass | 15173 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | fail | 20965 | eopte | target_gone: fp-election-eight_percent [screenshot](queue-failure.png) |
| 12 | birth-date | pass | 9507 |  |  |
| 13 | sign-out | fail | 25066 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](sign-out-failure.png) |

`queue-send` was not run because the ordered command did not include `--allow-send`. `queue` then reached the annual income-tax election prerequisite unset and failed when `fp-election-eight_percent` was absent. `sign-out` reached and pressed the confirmation, but the app remained on Account with the sign-out control still present and `gate-start` never appeared.
