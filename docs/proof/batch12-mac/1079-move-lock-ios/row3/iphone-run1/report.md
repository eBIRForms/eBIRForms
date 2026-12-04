# e2e 1079-move-background-suite on ios

App 3b291a9a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 7228 |  |  |
| 2 | 1079-move-background | fail | 217514 | home-after-background | wait_until timed out: node `frame` not found [screenshot](02-1079-move-background/failure.png) |
