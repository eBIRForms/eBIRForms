# Windows smoke recipe tables at local overlay ef86d302f1e04c452084c83a13c11e09c39f111e


## Exact `just e2e windows smoke --accounts mock`

| # | recipe | result | ms | failing step / note |
|---:|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 6150 |  |
| 2 | setup-start | pass | 1062 |  |
| 3 | sign-up | pass | 9550 |  |
| 4 | tax-year | pass | 6234 |  |
| 5 | navigate | pass | 11096 |  |
| 6 | open-2551q | pass | 9492 |  |
| 7 | money-boxes | pass | 16275 |  |
| 8 | sheet-press | pass | 10770 |  |
| 9 | delete-row | pass | 11232 |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 | needs --allow-send |
| 11 | queue | pass | 21962 |  |
| 12 | birth-date | pass | 3444 |  |
| 13 | sign-out | fail | 22591 | s10 `wait_until gate-start --timeout-ms 20000` — wait_until timed out: node `gate-start` not found |

## Supplemental `just e2e windows smoke --accounts mock --allow-send`

| # | recipe | result | ms | failing step / note |
|---:|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 4426 |  |
| 2 | setup-start | pass | 598 |  |
| 3 | sign-up | pass | 6563 |  |
| 4 | tax-year | pass | 3725 |  |
| 5 | navigate | pass | 8388 |  |
| 6 | open-2551q | pass | 8821 |  |
| 7 | money-boxes | pass | 16294 |  |
| 8 | sheet-press | pass | 10984 |  |
| 9 | delete-row | pass | 11445 |  |
| 10 | queue-send | pass | 23666 |  |
| 11 | queue | pass | 26442 |  |
| 12 | birth-date | pass | 3540 |  |
| 13 | sign-out | fail | 22562 | s10 `wait_until gate-start --timeout-ms 20000` — wait_until timed out: node `gate-start` not found |
