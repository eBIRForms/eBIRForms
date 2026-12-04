# e2e legacy524-owner-offer-suite on macos

App 2b597c4a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5065 |  |  |
| 2 | setup-start | pass | 1184 |  |  |
| 3 | sign-up | pass | 8237 |  |  |
| 4 | legacy524-owner-offer-add | fail | 11736 | legacy-one-visible | wait_until timed out: node `home-tp-111111114` not found [screenshot](04-legacy524-owner-offer-add/failure.png) |
