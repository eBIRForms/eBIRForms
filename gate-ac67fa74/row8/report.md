# e2e draft-gate-row8-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4808 |  |  |
| 2 | setup-start | pass | 582 |  |  |
| 3 | sign-up | pass | 7767 |  |  |
| 4 | draft-gate-row8-steps | fail | 6258 | what-page-owner | node `owner-lock-page` not found [screenshot](04-draft-gate-row8-steps/failure.png) |
