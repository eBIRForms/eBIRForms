# e2e smoke on Windows (--accounts mock)

App 0757514b, gpui-agent-cli 0.5.0, Windows build 20348.

| # | recipe | result | ms | PNG |
|---|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 3095 | no PNG: sign-in boundary forbids screenshot flags |
| 2 | setup-start | pass | 625 | final.png |
| 3 | sign-up | pass | 7076 | final.png |
| 4 | tax-year | pass | 4055 | final.png |
| 5 | navigate | pass | 9213 | final.png |
| 6 | open-2551q | pass | 9378 | final.png |
| 7 | money-boxes | pass | 15930 | final.png |
| 8 | sheet-press | pass | 10845 | final.png |
| 9 | delete-row | pass | 11671 | final.png |
| 10 | queue-send | pass | 24571 | final.png |
| 11 | queue | pass | 26803 | final.png |
| 12 | birth-date | pass | 3633 | final.png |
| 13 | sign-out | known gap | 11241 | final.png |

Receipts are the runner-owned `receipt.json` files copied unchanged except the runner's own token redaction. Evidence used only the loopback mock account server, invented fixture data, dry-run mode and a scratch rooms database; no production relay, production account server, real BIR, video, or real taxpayer data.
