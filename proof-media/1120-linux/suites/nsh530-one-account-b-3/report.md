# e2e nsh530-one-account-b on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-b | pass | 5769 |  |  |
| 2 | lock-b | fail | 6434 | lb7 | wait_until timed out: node `lock-forgot-note` not found [screenshot](02-lock-b/failure.png) |
