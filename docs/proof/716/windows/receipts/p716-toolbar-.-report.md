# e2e p716-suite on windows

App d8e2d2e2, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-2551q | pass | 333 |  |  |
| 2 | toolbar-and-keys | fail | 10381 | key-100 | node 2114 cannot receive native focus [screenshot](02-toolbar-and-keys/failure.png) |
| 3 | form-guide | not run | 0 |  | toolbar-and-keys failed and the suite needs it |
| 4 | outline | not run | 0 |  | toolbar-and-keys failed and the suite needs it |
| 5 | info | not run | 0 |  | toolbar-and-keys failed and the suite needs it |
