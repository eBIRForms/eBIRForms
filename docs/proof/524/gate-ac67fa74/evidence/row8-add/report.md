# e2e windows-524-row8-add-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh-pin | pass | 4703 |  |  |
| 2 | setup-start | pass | 724 |  |  |
| 3 | sign-up | pass | 7250 |  |  |
| 4 | gate524-row8-add | fail | 49271 | home-after-owner-pin | wait_until timed out: node `frame` not found [screenshot](04-gate524-row8-add/failure.png) |
