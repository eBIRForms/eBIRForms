# macOS smoke evidence for #871

Runs use `just e2e macos smoke --accounts mock` with the runner's loopback mock account server, scratch rooms data, no keychain and dry-run filing. Literal external `BIR_AUTH_BYPASS=1` is refused by mock mode; the runner pins bypass off itself.

| run | app commit | sign-in recipe | result | exact stop |
|---|---|---|---|---|
| before | `7b426ced` | `sign-in-mock-fresh` | fail | s7 `wait_until setup-solo --timeout-ms 20000`: `setup-solo` not found |
| after | `90861a4d` | `sign-in-mock-fresh` | known gap #872 | s8 `type set-pin-first $owner_pin`: `a press at (600, 509) did not give node 384 the focus: nothing has it` |

The after run proves the #871 blocker has moved past the original `setup-solo` stop into the new first-run device-PIN step. It cannot reach `setup-solo` because gpui-agent cannot focus the macOS PIN boxes (#872), so smoke recipes 2–13 are not run.

| # | recipe | before `7b426ced` | after `90861a4d` |
|---|---|---|---|
| 1 | sign-in-mock-fresh | fail s7 `wait_until setup-solo` | known gap #872 at s8 `type set-pin-first $owner_pin` |
| 2 | setup-start | not run | not run |
| 3 | sign-up | not run | not run |
| 4 | tax-year | not run | not run |
| 5 | navigate | not run | not run |
| 6 | open-2551q | not run | not run |
| 7 | money-boxes | not run | not run |
| 8 | sheet-press | not run | not run |
| 9 | delete-row | not run | not run |
| 10 | queue-send | not run | not run |
| 11 | queue | not run | not run |
| 12 | birth-date | not run | not run |
| 13 | sign-out | not run | not run |

`before-sign-in.png` and `after-sign-in.png` are the runner's exact failure captures. `sign-in-after.gif` is 7.7 seconds and 1.3 MB; `sign-in-after.mp4` is the complete processed machine recording of the after sign-in attempt. Reports and receipts are copied unchanged from `/Users/devin/e2e561-before/` and `/Users/devin/e2e871-after/`.
