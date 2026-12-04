# e2e draft-gate-row7d2-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | draft-gate-signin-pin | pass | 5070 |  |  |
| 2 | draft-gate-row7d2-steps | fail | 6996 | quit2 | unknown binding `menu.eBIRForms/Quit eBIRForms#35` [screenshot](02-draft-gate-row7d2-steps/failure.png) |
