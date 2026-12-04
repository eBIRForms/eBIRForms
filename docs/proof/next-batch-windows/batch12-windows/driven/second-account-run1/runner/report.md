# e2e second-account on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4582 |  |  |
| 2 | setup-a | pass | 620 |  |  |
| 3 | taxpayer-a | pass | 6702 |  |  |
| 4 | sign-out-a | pass | 2531 |  |  |
| 5 | sign-in-b | pass | 4645 |  |  |
| 6 | setup-b | pass | 584 |  |  |
| 7 | taxpayer-b | pass | 6522 |  |  |
| 8 | sign-out-b | pass | 2645 |  |  |
| 9 | sign-in-a-return | pass | 3562 |  |  |
| 10 | a-sees-a-not-b | pass | 906 |  |  |
