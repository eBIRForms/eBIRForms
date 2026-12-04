# e2e second-account on macos

App 6cad6883, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4893 |  |  |
| 2 | setup-a | pass | 609 |  |  |
| 3 | taxpayer-a | pass | 8240 |  |  |
| 4 | sign-out-a | pass | 2776 |  |  |
| 5 | sign-in-b | pass | 4807 |  |  |
| 6 | setup-b | pass | 593 |  |  |
| 7 | taxpayer-b | pass | 8107 |  |  |
| 8 | sign-out-b | pass | 2936 |  |  |
| 9 | sign-in-a-return | pass | 3779 |  |  |
| 10 | a-sees-a-not-b | pass | 690 |  |  |
