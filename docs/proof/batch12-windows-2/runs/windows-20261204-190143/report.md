# e2e j6-byhand2 on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1923 |  |  |
| 2 | legacy-unlock-one-pin | pass | 1175 |  |  |
| 3 | byhand-pad | fail | 240022 | pad | wait_until timed out: node `node-that-never-exists-padding` not found [screenshot](03-byhand-pad/failure.png) |
| 4 | byhand-tail | fail | 20030 | frame-before-relaunch | wait_until timed out: node `frame` not found [screenshot](04-byhand-tail/failure.png) |
| 5 | byhand-add-taxpayer | not run | 0 |  | byhand-tail failed and the suite needs it |
