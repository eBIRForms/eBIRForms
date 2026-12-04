# e2e lock-close-reopen-mock on linux

App 22606dda, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5805 |  |  |
| 2 | lock-close-reopen | fail | 197 | s2 `keybinding --id "$hide_key" --scope global` | unknown binding `menu.eBIRForms/Hide eBIRForms#61` [screenshot](02-lock-close-reopen/failure.png) |
