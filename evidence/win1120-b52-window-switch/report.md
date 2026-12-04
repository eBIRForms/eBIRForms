# e2e pin-reset-window-suite on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5256 |  |  |
| 2 | pin-reset-window-before | pass | 1551 |  |  |
| 3 | window-switch-minute | pass | 63399 |  |  |
| 4 | pin-reset-window-after | pass | 2774 |  |  |
