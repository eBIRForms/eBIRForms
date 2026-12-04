# e2e second-account on windows

App 96ef01ee, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4525 |  |  |
| 2 | setup-a | pass | 572 |  |  |
| 3 | taxpayer-a | pass | 6431 |  |  |
| 4 | sign-out-a | pass | 2601 |  |  |
| 5 | sign-in-b | pass | 4517 |  |  |
| 6 | setup-b | pass | 555 |  |  |
| 7 | taxpayer-b | pass | 6524 |  |  |
| 8 | sign-out-b | pass | 2668 |  |  |
| 9 | sign-in-a-return | pass | 3576 |  |  |
| 10 | a-sees-a-not-b | pass | 815 |  |  |
