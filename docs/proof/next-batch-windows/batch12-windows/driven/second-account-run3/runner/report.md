# e2e second-account on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4618 |  |  |
| 2 | setup-a | pass | 562 |  |  |
| 3 | taxpayer-a | pass | 6352 |  |  |
| 4 | sign-out-a | pass | 2617 |  |  |
| 5 | sign-in-b | pass | 4440 |  |  |
| 6 | setup-b | pass | 548 |  |  |
| 7 | taxpayer-b | pass | 6459 |  |  |
| 8 | sign-out-b | pass | 2618 |  |  |
| 9 | sign-in-a-return | pass | 3731 |  |  |
| 10 | a-sees-a-not-b | pass | 774 |  |  |
