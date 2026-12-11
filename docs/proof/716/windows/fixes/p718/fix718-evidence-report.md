# e2e p718-suite on windows

App f34a9843, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-2551q | pass | 292 |  |  |
| 2 | proof | fail | 3169 | theme1 | target_gone: tb-theme [screenshot](02-proof/failure.png) |
