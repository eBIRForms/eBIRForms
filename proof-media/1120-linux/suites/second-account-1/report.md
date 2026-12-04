# e2e second-account on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 5299 |  |  |
| 2 | setup-a | pass | 586 |  |  |
| 3 | taxpayer-a | pass | 9961 |  |  |
| 4 | sign-out-a | pass | 2542 |  |  |
| 5 | sign-in-b | pass | 5186 |  |  |
| 6 | setup-b | pass | 580 |  |  |
| 7 | taxpayer-b | pass | 9877 |  |  |
| 8 | sign-out-b | pass | 2554 |  |  |
| 9 | sign-in-a-return | pass | 4247 |  |  |
| 10 | a-sees-a-not-b | pass | 531 |  |  |
