# e2e two-accounts on android

App c418ca1f, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | a-sign-in | pass | 31908 |  |  |
| 2 | a-home-profile-draft-out | pass | 55002 |  |  |
| 3 | b-sign-in | pass | 31308 |  |  |
| 4 | b-home-neither-own-out | fail | 51077 | s14 | wait_until timed out: node `tab-home` not found [screenshot](04-b-home-neither-own-out/failure.png) |
| 5 | a-sign-in-again | not run | 0 |  | b-home-neither-own-out failed and the suite needs it |
| 6 | a-home-sees-own | not run | 0 |  | b-home-neither-own-out failed and the suite needs it |
