# e2e nsh530-one-account-a on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 5893 |  |  |
| 2 | lock-a | fail | 6295 | la7 | wait_until timed out: node `lock-forgot-note` not found [screenshot](02-lock-a/failure.png) |
