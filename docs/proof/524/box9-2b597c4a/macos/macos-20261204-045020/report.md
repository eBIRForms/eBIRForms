# e2e legacy524-helpdesk-empty-offer-suite on macos

App 2b597c4a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4880 |  |  |
| 2 | setup-helpdesk | pass | 2068 |  |  |
| 3 | legacy524-owner-offer-add | fail | 36211 | home-after-add | wait_until timed out: node `frame` not found [screenshot](03-legacy524-owner-offer-add/failure.png) |
