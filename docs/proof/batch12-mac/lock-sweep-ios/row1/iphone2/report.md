# e2e lock-sweep-recovery-suite on ios

App ec0c208b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10950 |  |  |
| 2 | lock-sweep-recovery | fail | 4 |  | recipe json: duplicate field `timeout_ms` at line 49 column 15 [screenshot](02-lock-sweep-recovery/failure.png) |
