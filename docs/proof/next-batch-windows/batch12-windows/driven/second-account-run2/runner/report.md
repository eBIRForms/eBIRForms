# e2e second-account on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4648 |  |  |
| 2 | setup-a | pass | 556 |  |  |
| 3 | taxpayer-a | pass | 6599 |  |  |
| 4 | sign-out-a | pass | 2746 |  |  |
| 5 | sign-in-b | pass | 4395 |  |  |
| 6 | setup-b | pass | 563 |  |  |
| 7 | taxpayer-b | pass | 6514 |  |  |
| 8 | sign-out-b | pass | 2747 |  |  |
| 9 | sign-in-a-return | pass | 3480 |  |  |
| 10 | a-sees-a-not-b | pass | 841 |  |  |
