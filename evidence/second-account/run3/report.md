# e2e second-account on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4544 |  |  |
| 2 | setup-a | pass | 583 |  |  |
| 3 | taxpayer-a | pass | 6569 |  |  |
| 4 | sign-out-a | pass | 2580 |  |  |
| 5 | sign-in-b | pass | 4467 |  |  |
| 6 | setup-b | pass | 568 |  |  |
| 7 | taxpayer-b | pass | 6555 |  |  |
| 8 | sign-out-b | pass | 2665 |  |  |
| 9 | sign-in-a-return | pass | 3482 |  |  |
| 10 | a-sees-a-not-b | pass | 821 |  |  |
