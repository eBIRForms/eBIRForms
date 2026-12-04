# e2e lock-sweep-recovery-suite on ios

App ec0c208b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10917 |  |  |
| 2 | lock-sweep-recovery | fail | 28652 | lock-after-return | wait_until timed out: node `owner-lock-page` not found [screenshot](02-lock-sweep-recovery/failure.png) |
