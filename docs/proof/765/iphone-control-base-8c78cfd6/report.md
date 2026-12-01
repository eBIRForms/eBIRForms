# e2e smoke on ios

App 2258d13f, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1672 |  |  |
| 2 | sign-up | fail | 19241 | s10 | wait_until timed out: node `new-tp-zip_code-opt-1000` not found [screenshot](02-sign-up/failure.png) |
