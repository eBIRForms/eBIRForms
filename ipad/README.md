# iPad smoke media for #876 / #735

Exact command:

```sh
just e2e ios smoke --accounts mock --record
```

Run on the iPad Pro 11-inch (M5) simulator, iOS 27.0, with the runner's loopback mock account server, scratch rooms data, no keychain and dry-run filing. No production sign-in, production relay, live SFTP, real BIR, or store Submit was used.

The local app commit was `2c9a4cee0b9efba3f6ca0688f3677333c66e2544`: #873 `58c84829f60dbf25362e77875a53ac96eb1452d8` plus a local-only merge of #876 `90861a4d4d3cf22530ca9c084b3a3be28eeca3c7` on `origin/main` `7b426ced962a1e1217bdad2801213e9b813720d5`. Its tree is exactly the same tree as the iPhone overlay commit `a0fba3935b3b019408dd57257fff535e4bae5d7a` (`ea9fd151208d051dbf09a5bed102ad959cdd74ec`). Kit `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; `nsh 0.6.1 (c47f05e)`; gpui-agent-cli 0.5.0.

`sign-in-mock-fresh.mp4` is the complete sign-in recipe recording, recompressed only so the six sign-in code boxes are covered while the mock code is typed. `sign-in-mock-fresh.gif` is the same flow at 1.35x speed: 9.1 s and under 1 MB. The PIN itself is already shown only as dots by the app.

## Result table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12710 |  |  |
| 2 | setup-start | pass | 1741 |  |  |
| 3 | sign-up | pass | 26006 |  |  |
| 4 | tax-year | pass | 13255 |  |  |
| 5 | navigate | pass | 4131 |  |  |
| 6 | open-2551q | pass | 4067 |  |  |
| 7 | money-boxes | pass | 17351 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12750 |  |  |
| 9 | delete-row | pass | 15339 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | fail | 21341 | eopte | target_gone: fp-election-eight_percent [screenshot](queue-failure.png) |
| 12 | birth-date | pass | 10230 |  |  |
| 13 | sign-out | fail | 24586 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](sign-out-failure.png) |

`queue-send` was not run because the ordered command did not include `--allow-send`. `queue` then reached the annual income-tax election prerequisite unset and failed when `fp-election-eight_percent` was absent. `sign-out` reached and pressed the confirmation, but the app remained on Account with the sign-out control still present and `gate-start` never appeared. These are the same known rows as the iPhone run; ownership is unchanged.
