# e2e smoke on Linux (--accounts mock)

App 839af5d5, gpui-agent-cli 0.5.0, Ubuntu 24.04 container on an Ubuntu 22.04 host, Xvfb on :77 with `GDK_BACKEND=x11 GSK_RENDERER=cairo` (without the cairo renderer the window never draws under Xvfb). The 420 px-wide window uses the narrow layout, so the narrow (phone-shape) recipe variants apply, without mobile system actions.

| # | recipe | result | ms | PNG |
|---|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 3355 | no PNG: sign-in boundary forbids screenshot flags |
| 2 | setup-start | pass | 558 | final.png |
| 3 | sign-up | pass | 11096 | final.png |
| 4 | tax-year | pass | 6800 | final.png |
| 5 | navigate | pass | 2012 | final.png |
| 6 | open-2551q | pass | 1457 | final.png |
| 7 | money-boxes | pass | 12900 | final.png |
| 8 | sheet-press | pass | 10178 | final.png |
| 9 | delete-row | pass | 10170 | final.png |
| 10 | queue-send | pass | 26908 | final.png |
| 11 | queue | pass | 25507 | final.png |
| 12 | birth-date | pass | 6270 | final.png |
| 13 | sign-out | pass | 2631 | final.png |

Receipts are the runner-owned `receipt.json` files copied unchanged except the runner's own token redaction and the scrubbing of home-folder paths to `%HOME%`. Evidence used only the loopback mock account server, invented fixture data, dry-run mode and a scratch rooms database; no production relay, production account server, real BIR, video, or real taxpayer data.

## The sign-out Linux gap does not reproduce

The earlier Linux gap — "the date sheet birth-date left open occludes the account menu" (sign-out s1, 2026-11-27, gpui-agent-cli 0.4.1) — does not exist at app 839af5d5 with cli 0.5.0: birth-date ends back on the taxpayer profile with the sheet closed, and sign-out passes through explicit steps (every press followed by its assertion, final screenshot on the locked gate). The linux `known_gap` notes on delete-row and birth-date are left in place as guards; neither step failed.

## What this branch changed in the suite

- `sheet-press` had no Linux variant and was skipped. The narrow layout differs from the desktop one: the form header with `fp-save-state` lives inside the form's scroll view, so after the Part IV sheet work it is scrolled out of the viewport. `sheet-press-linux.json` is the phone variant plus an explicit scroll back to the top (`s11a`) proven by `fp-part-0` (`s11b`) before the save-state assertion; every press is followed by an assertion.
- `money-boxes` carried a standing `may_scroll` allowance for Linux s10. No step of the passing run scrolled to reach its target, so the allowance is removed; the suite passed without it.
