# e2e lock-quit-reopen-mock on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5921 |  |  |
| 2 | lock-quit-reopen | fail | 47 | quit | unknown binding `menu.eBIRForms/Quit eBIRForms#63` [screenshot](02-lock-quit-reopen/failure.png) |
