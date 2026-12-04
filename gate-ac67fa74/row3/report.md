# e2e draft-gate-row3-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | draft-gate-signin-pin | pass | 4644 |  |  |
| 2 | draft-gate-row3-steps | fail | 126132 | home | wait_until timed out: node `frame` not found [screenshot](02-draft-gate-row3-steps/failure.png) |
