# e2e store-shots-apple on macos

App b02e339a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | store-orientation-start | skipped | 0 |  | no desktop variant |
| 2 | store-sign-in | pass | 5464 |  |  |
| 3 | setup-start | pass | 653 |  |  |
| 4 | sign-up | pass | 7427 |  |  |
| 5 | tax-year | pass | 6604 |  |  |
| 6 | store-seed-forms | pass | 13348 |  |  |
| 7 | store-seed-facts | pass | 235 |  |  |
| 8 | open-2551q | pass | 2739 |  |  |
| 9 | store-capture | pass | 24206 |  |  |
| 10 | store-print-close | skipped | 0 |  | no desktop variant |
| 11 | store-capture-after-print | skipped | 0 |  | no desktop variant |
| 12 | store-capture-landscape | skipped | 0 |  | no desktop variant |
| 13 | store-orientation-finish | skipped | 0 |  | no desktop variant |
