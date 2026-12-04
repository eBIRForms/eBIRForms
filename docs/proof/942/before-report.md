# e2e client-handoff on linux

App 4129e7bd, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5296 |  |  |
| 2 | setup-start | pass | 619 |  |  |
| 3 | sign-up | pass | 10351 |  |  |
| 4 | client-second-profile | pass | 60 |  |  |
| 5 | linux-enable-client-handoff | pass | 3692 |  |  |
| 6 | linux-client-sign-in-open | fail | 11983 | s9 | wait_until timed out: node `sign-in` not found [screenshot](06-linux-client-sign-in-open/failure.png) |
