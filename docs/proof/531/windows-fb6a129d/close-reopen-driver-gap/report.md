# e2e windows-close-reopen-mock on windows

App fb6a129d, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5059 |  |  |
| 2 | windows-close-reopen | setup | 111 | s1 `wait_until frame --timeout-ms 20000` | $close_key: after s1: no keybinding has chord cmd-w/ctrl-w [screenshot](02-windows-close-reopen/failure.png) |
