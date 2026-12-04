# e2e lock-forgot-mock on ios

App db379a49, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 9422 |  |  |
| 2 | lock-forgot-mock | pass | 10085 |  |  |
| 3 | pin-reset-mails | pass | 0 |  |  |
