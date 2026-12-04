# e2e second-account on macos

App c7054724, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4863 |  |  |
| 2 | setup-a | pass | 624 |  |  |
| 3 | taxpayer-a | pass | 8213 |  |  |
| 4 | sign-out-a | pass | 3214 |  |  |
| 5 | sign-in-b | pass | 4808 |  |  |
| 6 | setup-b | pass | 556 |  |  |
| 7 | taxpayer-b | pass | 8137 |  |  |
| 8 | sign-out-b | pass | 2916 |  |  |
| 9 | sign-in-a-return | pass | 3850 |  |  |
| 10 | a-sees-a-not-b | pass | 706 |  |  |
