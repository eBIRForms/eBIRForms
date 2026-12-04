# e2e sweep-run-k3enter on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5237 |  |  |
| 2 | nav | pass | 2887 |  |  |
| 3 | k3enter | fail | 1781 | pin-state | node `owner-lock-page` not found [screenshot](03-k3enter/failure.png) |
