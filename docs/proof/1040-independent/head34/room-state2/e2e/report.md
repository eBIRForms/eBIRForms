# e2e legacy-unlock-room-state-suite on macos

App 34d09921, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-signin | pass | 2080 |  |  |
| 2 | legacy-unlock-room-state | fail | 30896 | s3 `wait_until migration-offer --timeout-ms 30000 --screenshot` | wait_until timed out: node `migration-offer` not found [screenshot](02-legacy-unlock-room-state/failure.png) |
