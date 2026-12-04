# e2e second-account on windows

App 96ef01ee, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4442 |  |  |
| 2 | setup-a | pass | 560 |  |  |
| 3 | taxpayer-a | pass | 6393 |  |  |
| 4 | sign-out-a | pass | 2583 |  |  |
| 5 | sign-in-b | pass | 4571 |  |  |
| 6 | setup-b | pass | 588 |  |  |
| 7 | taxpayer-b | pass | 6544 |  |  |
| 8 | sign-out-b | pass | 2693 |  |  |
| 9 | sign-in-a-return | pass | 3665 |  |  |
| 10 | a-sees-a-not-b | pass | 760 |  |  |
