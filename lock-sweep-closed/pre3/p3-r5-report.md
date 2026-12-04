# e2e sweep-run-c-r5 on linux

App 99b37820, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5264 |  |  |
| 2 | plant | pass | 96 |  |  |
| 3 | plant-client | pass | 264 |  |  |
| 4 | enable | pass | 3742 |  |  |
| 5 | r5a | pass | 2712 |  |  |
| 6 | r5b | pass | 1221 |  |  |
| 7 | r5cap | fail | 79 | dump | node `zz-dump-r5` not found [screenshot](07-r5cap/failure.png) |
