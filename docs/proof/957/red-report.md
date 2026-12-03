# e2e faceid-offer on ios

App 09493d71, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-faceid-offer | pass | 9641 |  |  |
| 2 | faceid-offer-inactive | fail | 730 | not-covered | node `app-switcher-cover` exists but should be absent [screenshot](02-faceid-offer-inactive/failure.png) |
