# e2e smoke on Android (--accounts mock)

App 370de14433444c7b8ed6e09e06e750bb91826170, gpui-agent-cli 0.5.0, emulator image Android API 36 google_apis/x86_64 (pixel_7 AVD), host mobile (phone).

| # | recipe | result | ms | PNG | note |
|---|---|---|---:|---|---|
| 1 | sign-in-mock-fresh | pass | 4863 |  | no PNG: sign-in boundary forbids screenshots |
| 2 | setup-start | pass | 1492 | final.png |  |
| 3 | sign-up | pass | 12419 | final.png |  |
| 4 | tax-year | pass | 10170 | final.png |  |
| 5 | navigate | pass | 3370 | final.png |  |
| 6 | open-2551q | pass | 3270 | final.png |  |
| 7 | money-boxes | pass | 21274 | final.png |  |
| 8 | sheet-press | pass | 11831 | final.png |  |
| 9 | delete-row | pass | 16847 | final.png |  |
| 10 | queue-send | known gap | 0 |  | not run: needs --allow-send; send intentionally out of scope |
| 11 | queue | pass | 48397 | final.png |  |
| 12 | birth-date | pass | 13596 | final.png |  |
| 13 | sign-out | pass | 3952 | final.png |  |

Receipts are the runner-owned merged `receipt.json` files with host-local paths reduced to `$HOME`. Evidence used only the loopback mock account server, invented fixture data, dry-run mode and a scratch rooms database; no production relay, production account server, real BIR, video, or real taxpayer data.

The direct row press inside an Android picker sheet is the already documented gpui-agent sheet gap (hexuria/nsh-gpui-agent#13): painted sheet rows have no native view to the driver. The queue recipe uses the picker search and Enter, which chooses the sole enabled match, so the validation outcome is still proven.
