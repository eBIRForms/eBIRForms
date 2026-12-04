# e2e legacy524-owner-offer-suite on macos

App 9dac0c4a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4926 |  |  |
| 2 | setup-start | pass | 627 |  |  |
| 3 | sign-up | pass | 8191 |  |  |
| 4 | legacy524-owner-offer-add | fail | 25385 | offer-after-unlock | wait_until timed out: node `migration-offer` not found [screenshot](04-legacy524-owner-offer-add/failure.png) |
