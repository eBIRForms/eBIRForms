# e2e legacy-unlock-fixed-suite on macos

App 5addff23, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-signin | pass | 2149 |  |  |
| 2 | legacy-unlock-fixed | fail | 30888 | s3 `wait_until frame --timeout-ms 30000 --screenshot` | wait_until timed out: node `frame` not found [screenshot](https://app.devin.ai/attachments/3d962c4c-056f-47df-a0d5-95f5b6916e4b/failure.png) |
