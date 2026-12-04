# e2e second-account on windows

App a2557f67, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4566 |  |  |
| 2 | setup-a | pass | 570 |  |  |
| 3 | taxpayer-a | pass | 6630 |  |  |
| 4 | sign-out-a | pass | 2563 |  |  |
| 5 | sign-in-b | pass | 4450 |  |  |
| 6 | setup-b | pass | 547 |  |  |
| 7 | taxpayer-b | pass | 6374 |  |  |
| 8 | sign-out-b | pass | 2580 |  |  |
| 9 | sign-in-a-return | pass | 3602 |  |  |
| 10 | a-sees-a-not-b | pass | 869 |  |  |
