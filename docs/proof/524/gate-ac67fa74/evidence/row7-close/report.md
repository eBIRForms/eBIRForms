# e2e windows-524-row7-close-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh-pin | pass | 4575 |  |  |
| 2 | setup-start | pass | 913 |  |  |
| 3 | sign-up | pass | 7609 |  |  |
| 4 | gate524-row7-close | fail | 33788 | offer-after-owner-pin | wait_until timed out: node `migration-offer` not found [screenshot](04-gate524-row7-close/failure.png) |
