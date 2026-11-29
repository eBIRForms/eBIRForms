driver: gpui-agent-cli 0.5.0

# PR #722 iPhone proof: 2551Q tax relief

- App commit: `da9117dd86dedea01082414a2683ac1724370ac9`
- `nsh --version`: `nsh 0.6.1 (8c78cfd)`
- `../nsh` commit: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- Device: iPhone 17 Pro Simulator `405F45A9-B471-47B7-A5D9-E545EA624713`, the only booted Simulator
- Run environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1` as `SIMCTL_CHILD_*`; scratch database; no Queue, Send or Submit; no simctl taps or OS input

Command run:

```sh
just e2e ios /Users/devin/BuwizNsh/pr722-ios-suite/relief-2551q-ios-suite.json --record \
  --out /Users/devin/BuwizNsh/evidence/pr722-ios-final4 --cli /Users/devin/.cargo/bin/gpui-agent
```

The exact suite and recipe files are committed under `recipes/`. They are the PR's `relief-2551q-suite` with only these iPhone-proof adaptations:

1. The `no-closed` step is screenshot-flagged so Item 12 = No clearing Item 12A is visible.
2. iOS presents the print preview in UIKit's native print sheet, outside the app's semantic tree. The two `wait_until print-window` waits can never see that sheet, so they were replaced by waits for the app's print-preparation toast to disappear, with the screenshot taken then. The native sheet itself is the screenshot evidence.
3. Because gpui-agent cannot press UIKit print sheet's Close button and OS input was forbidden, the data-plane navigation recipe creates an invented second scratch taxpayer, switches to it and back to the demo taxpayer. That taxpayer switch invokes the app's own protection which dismisses the native print sheet before the treaty half continues.
4. No picker-sheet known gap occurred: gpui-agent opened the bottom sheet and pressed both `Special Rate` and `International Tax Treaty`; hexuria/nsh-gpui-agent#13 was not needed.

`report.md` is the suite table and `report.json` its machine-readable copy:

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | setup-2551q | pass | 1334 |
| 2 | relief-2551q | pass | 16921 |
| 3 | nav-filings-after-special-print | pass | 1300 |
| 4 | relief-2551q-treaty | pass | 15222 |

Window-plane screenshots:

- `12a-choices-open.png` — Item 12A's closed list open with exactly `Special Rate` and `International Tax Treaty`.
- `after-pick-special-rate.png` — after picking Special Rate.
- `after-reopen-special-rate.png` — after saving and reopening, Special Rate is still shown.
- `item12-no-clearing-12a.png` — Item 12 = No and Item 12A is gone.
- `after-pick-international-tax-treaty.png` — after picking International Tax Treaty.
- `after-reopen-international-tax-treaty.png` — after saving and reopening, International Tax Treaty is still shown.

Native iOS print-preview screenshots:

- `print-special-rate-preview.png` — the full UIKit print sheet for the Special Rate return.
- `print-special-rate-label.png` — enlarged crop of the same screenshot; Item 12A prints `SPECIAL RATE`, not `1`.
- `print-international-tax-treaty-preview.png` — the full UIKit print sheet for the International Tax Treaty return.
- `print-international-tax-treaty-label.png` — enlarged crop of the same screenshot; Item 12A prints `INTERNATIONAL TAX TREATY`, not `2`.

`iphone-proof.mp4` is a 28.9-second concatenation of the two window-plane gpui-agent recipe recordings. The scratch database was removed by the runner.
