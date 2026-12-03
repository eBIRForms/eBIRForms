# e2e store-shots-apple on macos

App 7b900d71, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | store-sign-in | pass | 4983 |  |  |
| 2 | setup-start | pass | 654 |  |  |
| 3 | sign-up | pass | 7745 |  |  |
| 4 | tax-year | pass | 6102 |  |  |
| 5 | open-2551q | pass | 1849 |  |  |
| 6 | money-boxes | pass | 22289 |  |  |
| 7 | store-capture | fail | 1915 | home1 | target_gone: tab-home [screenshot](07-store-capture/failure.png) |
