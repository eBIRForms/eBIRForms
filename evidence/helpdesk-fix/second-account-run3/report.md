# e2e second-account on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4558 |  |  |
| 2 | setup-a | pass | 616 |  |  |
| 3 | taxpayer-a | pass | 6800 |  |  |
| 4 | sign-out-a | pass | 2807 |  |  |
| 5 | sign-in-b | pass | 4495 |  |  |
| 6 | setup-b | pass | 569 |  |  |
| 7 | taxpayer-b | pass | 6543 |  |  |
| 8 | sign-out-b | pass | 2726 |  |  |
| 9 | sign-in-a-return | pass | 3502 |  |  |
| 10 | a-sees-a-not-b | pass | 828 |  |  |
