# e2e real-upgrade-row on linux

App ff946410, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 2563 |  |  |
| 2 | real-upgrade-proof | fail | 37974 | home-again | wait_until timed out: node `frame` not found [screenshot](02-real-upgrade-proof/failure.png) |
