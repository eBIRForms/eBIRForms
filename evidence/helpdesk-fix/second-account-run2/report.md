# e2e second-account on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4539 |  |  |
| 2 | setup-a | pass | 547 |  |  |
| 3 | taxpayer-a | pass | 6591 |  |  |
| 4 | sign-out-a | pass | 2691 |  |  |
| 5 | sign-in-b | pass | 4562 |  |  |
| 6 | setup-b | pass | 584 |  |  |
| 7 | taxpayer-b | pass | 6405 |  |  |
| 8 | sign-out-b | pass | 2739 |  |  |
| 9 | sign-in-a-return | pass | 3550 |  |  |
| 10 | a-sees-a-not-b | pass | 846 |  |  |
