# e2e draft-gate-row7d-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | draft-gate-signin-pin | pass | 4707 |  |  |
| 2 | draft-gate-row7d-steps | fail | 6160 | owner-back | node `owner-lock-page` not found [screenshot](02-draft-gate-row7d-steps/failure.png) |
