# e2e legacy-unlock-interrupt-suite on macos

App 34d09921, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-signin | pass | 2057 |  |  |
| 2 | legacy-unlock-interrupt | fail | 88028 | s3 `wait_until frame --timeout-ms 300000 --screenshot` | connection closed |
