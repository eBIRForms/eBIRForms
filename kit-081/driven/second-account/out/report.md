# e2e second-account on windows

App 6cad6883, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4924 |  |  |
| 2 | setup-a | pass | 629 |  |  |
| 3 | taxpayer-a | pass | 7109 |  |  |
| 4 | sign-out-a | pass | 2969 |  |  |
| 5 | sign-in-b | pass | 4688 |  |  |
| 6 | setup-b | pass | 630 |  |  |
| 7 | taxpayer-b | pass | 6968 |  |  |
| 8 | sign-out-b | pass | 2863 |  |  |
| 9 | sign-in-a-return | pass | 3771 |  |  |
| 10 | a-sees-a-not-b | pass | 783 |  |  |
