# e2e two-accounts on android

App 402a61c4, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | a-sign-in | fail | 9241 | s7 `type gate-code-boxes $code_1` | node 164 is not a text input [screenshot](01-a-sign-in/failure.png) |
| 2 | a-home-profile-draft-out | not run | 0 |  | a-sign-in failed and the suite needs it |
| 3 | b-sign-in | not run | 0 |  | a-sign-in failed and the suite needs it |
| 4 | b-home-neither-own-out | not run | 0 |  | a-sign-in failed and the suite needs it |
| 5 | a-sign-in-again | not run | 0 |  | a-sign-in failed and the suite needs it |
| 6 | a-home-sees-own | not run | 0 |  | a-sign-in failed and the suite needs it |
