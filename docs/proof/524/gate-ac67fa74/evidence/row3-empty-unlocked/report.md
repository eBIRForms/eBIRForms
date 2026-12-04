# e2e windows-524-gate-row3-empty-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh-pin | pass | 4525 |  |  |
| 2 | setup-start | pass | 749 |  |  |
| 3 | gate524-empty-unlocked | fail | 43483 | home-after-owner-pin | wait_until timed out: node `frame` not found [screenshot](03-gate524-empty-unlocked/failure.png) |
