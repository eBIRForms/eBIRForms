# e2e account-confirmations on ios

App 48c63caa, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10988 |  |  |
| 2 | setup-start | pass | 1761 |  |  |
| 3 | sign-up | pass | 25898 |  |  |
| 4 | tax-year | pass | 15308 |  |  |
| 5 | profile-facts | pass | 1114 |  |  |
| 6 | fill-valid-2551q | pass | 25957 |  |  |
| 7 | feed-stage-sync | pass | 1308 |  |  |
| 8 | feed-match-raw-proof | pass | 11386 |  |  |
