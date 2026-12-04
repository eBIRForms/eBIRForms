# e2e legacy524-ios-owner-offer-suite on ios

App 2b597c4a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12552 |  |  |
| 2 | setup-start | pass | 1728 |  |  |
| 3 | sign-up | pass | 27433 |  |  |
| 4 | legacy524-ios-owner-offer-add | fail | 21856 | legacy-one-visible | wait_until timed out: node `home-tp-111111114` not found [screenshot](04-legacy524-ios-owner-offer-add/failure.png) |
