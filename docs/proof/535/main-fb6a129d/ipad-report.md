# e2e faceid-535-proof on ios

App fb6a129d, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-faceid-offer | pass | 12270 |  |  |
| 2 | faceid-535-positive-phone | fail | 18264 | biobutton | wait_until timed out: node `lock-biometric` not found [screenshot](02-faceid-535-positive-phone/failure.png) |
