# e2e two-accounts on android

App 525f9374, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | a-sign-in | pass | 30206 |  |  |
| 2 | a-home-profile-draft-out | pass | 48898 |  |  |
| 3 | b-sign-in | pass | 28738 |  |  |
| 4 | b-home-neither-own-out | pass | 53255 |  |  |
| 5 | a-sign-in-again | pass | 28763 |  |  |
| 6 | a-home-sees-own | pass | 31124 |  |  |
