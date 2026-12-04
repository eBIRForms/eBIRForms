# e2e second-account on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4580 |  |  |
| 2 | setup-a | pass | 586 |  |  |
| 3 | taxpayer-a | pass | 6696 |  |  |
| 4 | sign-out-a | pass | 2747 |  |  |
| 5 | sign-in-b | pass | 4574 |  |  |
| 6 | setup-b | pass | 626 |  |  |
| 7 | taxpayer-b | pass | 6708 |  |  |
| 8 | sign-out-b | pass | 2703 |  |  |
| 9 | sign-in-a-return | pass | 3451 |  |  |
| 10 | a-sees-a-not-b | pass | 912 |  |  |
