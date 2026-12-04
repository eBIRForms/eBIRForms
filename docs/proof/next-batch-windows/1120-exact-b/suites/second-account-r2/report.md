# e2e second-account on windows

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4554 |  |  |
| 2 | setup-a | pass | 611 |  |  |
| 3 | taxpayer-a | pass | 6583 |  |  |
| 4 | sign-out-a | pass | 2743 |  |  |
| 5 | sign-in-b | pass | 4509 |  |  |
| 6 | setup-b | pass | 608 |  |  |
| 7 | taxpayer-b | pass | 6679 |  |  |
| 8 | sign-out-b | pass | 2650 |  |  |
| 9 | sign-in-a-return | pass | 3526 |  |  |
| 10 | a-sees-a-not-b | pass | 903 |  |  |
