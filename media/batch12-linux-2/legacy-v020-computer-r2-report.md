# e2e legacy-v020-computer on linux

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-legacy-mock | pass | 2596 |  |  |
| 2 | legacy-v020-computer | fail | 20075 | s1 `wait_until legacy-unlock-computer --timeout-ms 20000 --screenshot` | wait_until timed out: node `legacy-unlock-computer` not found [screenshot](02-legacy-v020-computer/failure.png) |
