# e2e second-account on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4512 |  |  |
| 2 | setup-a | pass | 579 |  |  |
| 3 | taxpayer-a | pass | 6485 |  |  |
| 4 | sign-out-a | pass | 2635 |  |  |
| 5 | sign-in-b | pass | 4672 |  |  |
| 6 | setup-b | pass | 558 |  |  |
| 7 | taxpayer-b | pass | 6453 |  |  |
| 8 | sign-out-b | pass | 2781 |  |  |
| 9 | sign-in-a-return | pass | 3570 |  |  |
| 10 | a-sees-a-not-b | pass | 792 |  |  |
