# e2e lock-sweep-recovery-suite on ios

App ec0c208b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11379 |  |  |
| 2 | lock-sweep-recovery | fail | 6648 | tap-key-done-under-lock | occluded_by: app-switcher-cover [screenshot](02-lock-sweep-recovery/failure.png) |
