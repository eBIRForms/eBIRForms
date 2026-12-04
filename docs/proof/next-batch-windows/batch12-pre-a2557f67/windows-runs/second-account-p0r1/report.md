# e2e second-account on windows

App a2557f67, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4519 |  |  |
| 2 | setup-a | pass | 579 |  |  |
| 3 | taxpayer-a | pass | 6601 |  |  |
| 4 | sign-out-a | pass | 2632 |  |  |
| 5 | sign-in-b | pass | 4429 |  |  |
| 6 | setup-b | pass | 546 |  |  |
| 7 | taxpayer-b | pass | 6620 |  |  |
| 8 | sign-out-b | pass | 2714 |  |  |
| 9 | sign-in-a-return | pass | 3475 |  |  |
| 10 | a-sees-a-not-b | pass | 786 |  |  |
