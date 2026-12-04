# e2e legacy524-face-existing-locked-match-suite on ios

App ac67fa74, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12339 |  |  |
| 2 | legacy524-faceid-decline | pass | 1634 |  |  |
| 3 | setup-start | pass | 1710 |  |  |
| 4 | sign-up | pass | 28506 |  |  |
| 5 | legacy524-faceid-enable-phone | pass | 7024 |  |  |
| 6 | legacy524-face-existing-locked-match | fail | 12942 | old-pin | occluded_by: app-switcher-cover [screenshot](06-legacy524-face-existing-locked-match/failure.png) |
