# e2e second-account on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 5334 |  |  |
| 2 | setup-a | pass | 577 |  |  |
| 3 | taxpayer-a | pass | 10104 |  |  |
| 4 | sign-out-a | pass | 2619 |  |  |
| 5 | sign-in-b | pass | 5176 |  |  |
| 6 | setup-b | pass | 574 |  |  |
| 7 | taxpayer-b | pass | 9982 |  |  |
| 8 | sign-out-b | pass | 2522 |  |  |
| 9 | sign-in-a-return | pass | 4171 |  |  |
| 10 | a-sees-a-not-b | pass | 518 |  |  |
