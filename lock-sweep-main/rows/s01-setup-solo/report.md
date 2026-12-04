# e2e sweep-setup-solo on linux

App ff946410, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5376 |  |  |
| 2 | probe1 | pass | 1775 |  |  |
| 3 | probe2 | fail | 115 | probe-control | target_gone: setup-solo [screenshot](03-probe2/failure.png) |
