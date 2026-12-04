# e2e sweep-run-c-r8 on linux

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5332 |  |  |
| 2 | wide | pass | 202 |  |  |
| 3 | navkey | pass | 2889 |  |  |
| 4 | r8relaunch | pass | 7660 |  |  |
| 5 | r8signin | fail | 108 | type-tin | target_gone: auth-tin [screenshot](05-r8signin/failure.png) |
| 6 | r8sec | pass | 859 |  |  |
