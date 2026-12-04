# e2e sweep-run-c-r5 on linux

App 2c88f160, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5289 |  |  |
| 2 | plant | pass | 160 |  |  |
| 3 | plant-client | pass | 140 |  |  |
| 4 | enable | pass | 3892 |  |  |
| 5 | r5a | pass | 1867 |  |  |
| 6 | r5b | pass | 1312 |  |  |
| 7 | r5cap | fail | 55 | dump | node `zz-dump-r5` not found [screenshot](07-r5cap/failure.png) |
