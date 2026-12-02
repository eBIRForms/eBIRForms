# e2e sign-out-mock on Windows (--accounts mock)

App 0757514b, gpui-agent-cli 0.5.0, Windows build 20348.

| # | recipe | result | ms | PNG |
|---|---|---|---:|---|
| 1 | sign-in-mock | pass | 3592 | no PNG: sign-in boundary forbids screenshot flags |
| 2 | sign-out-mock | pass | 2931 | final.png |

Receipts are the runner-owned `receipt.json` files copied unchanged except the runner's own token redaction. Evidence used only the loopback mock account server, invented fixture data, dry-run mode and a scratch rooms database; no production relay, production account server, real BIR, video, or real taxpayer data.
