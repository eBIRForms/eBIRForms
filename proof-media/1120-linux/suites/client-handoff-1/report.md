# e2e client-handoff on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5770 |  |  |
| 2 | setup-start | pass | 528 |  |  |
| 3 | sign-up | pass | 11050 |  |  |
| 4 | client-second-profile | pass | 172 |  |  |
| 5 | linux-enable-client-handoff | pass | 4251 |  |  |
| 6 | linux-client-sign-in-open | pass | 1876 |  |  |
| 7 | linux-client-sign-in-submit | pass | 1374 |  |  |
| 8 | linux-client-scope-proof | pass | 947 |  |  |
| 9 | linux-owner-return | pass | 2888 |  |  |
