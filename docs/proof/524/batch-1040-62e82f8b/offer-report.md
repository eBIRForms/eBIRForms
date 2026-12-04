# e2e legacy524-offer-suite on macos

App 62e82f8b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4746 |  |  |
| 2 | setup-start | pass | 640 |  |  |
| 3 | sign-up | pass | 8268 |  |  |
| 4 | legacy524-offer-twice | fail | 25705 | first-owner-lock | wait_until timed out: node `owner-lock-page` not found [screenshot](04-legacy524-offer-twice/failure.png) |
