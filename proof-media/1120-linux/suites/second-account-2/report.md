# e2e second-account on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 5248 |  |  |
| 2 | setup-a | pass | 492 |  |  |
| 3 | taxpayer-a | pass | 10021 |  |  |
| 4 | sign-out-a | pass | 2532 |  |  |
| 5 | sign-in-b | pass | 5191 |  |  |
| 6 | setup-b | pass | 569 |  |  |
| 7 | taxpayer-b | pass | 9891 |  |  |
| 8 | sign-out-b | pass | 2551 |  |  |
| 9 | sign-in-a-return | pass | 4358 |  |  |
| 10 | a-sees-a-not-b | pass | 523 |  |  |
