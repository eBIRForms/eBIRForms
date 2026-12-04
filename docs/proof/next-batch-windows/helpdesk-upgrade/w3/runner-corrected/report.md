# e2e w3-valid-suite on windows

App 6c7d7012, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1913 |  |  |
| 2 | w1-first-run-proof | fail | 21128 | home-frame | wait_until timed out: node `frame` not found [screenshot](02-w1-first-run-proof/failure.png) |
| 3 | w1-relaunch-to-signin | not run | 0 |  | w1-first-run-proof failed and the suite needs it |
