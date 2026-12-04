# e2e legacy524-face-empty-locked-match-suite on ios

App ac67fa74, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12688 |  |  |
| 2 | legacy524-faceid-decline | pass | 1681 |  |  |
| 3 | setup-helpdesk | pass | 4791 |  |  |
| 4 | legacy524-faceid-enable-phone | pass | 6854 |  |  |
| 5 | legacy524-face-empty-locked-match | fail | 12389 | old-pin | occluded_by: app-switcher-cover [screenshot](05-legacy524-face-empty-locked-match/failure.png) |
