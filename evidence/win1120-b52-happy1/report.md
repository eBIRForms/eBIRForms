# e2e pin-reset-windows-proof on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 16396 |  |  |
| 2 | lock-forgot-mock | pass | 7380 |  |  |
| 3 | pin-reset-mails | pass | 0 |  |  |
