# e2e firstclaim-owner-gate-suite on ios

App ?, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-unanswered | pass | 9056 |  |  |
| 2 | terminate-plant-locked-relaunch | pass | 11784 |  |  |
| 3 | owner-gate-proof | fail | 85626 | owner-after-old-away | wait_until timed out: node `owner-lock-page` not found [screenshot](03-owner-gate-proof/failure.png) |
