# e2e legacy524-add-twice-suite on macos

App c9c0c60f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4899 |  |  |
| 2 | setup-start | pass | 678 |  |  |
| 3 | sign-up | pass | 8054 |  |  |
| 4 | legacy524-offer-twice | fail | 24990 | first-owner-lock | wait_until timed out: node `owner-lock-page` not found [screenshot](04-legacy524-offer-twice/failure.png) |
