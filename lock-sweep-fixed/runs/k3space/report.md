# e2e sweep-run-k3space on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5238 |  |  |
| 2 | nav | pass | 4571 |  |  |
| 3 | k3space | fail | 1818 | pin-state | node `owner-lock-page` not found [screenshot](03-k3space/failure.png) |
