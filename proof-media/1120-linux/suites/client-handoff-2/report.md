# e2e client-handoff on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5324 |  |  |
| 2 | setup-start | pass | 598 |  |  |
| 3 | sign-up | pass | 10210 |  |  |
| 4 | client-second-profile | pass | 146 |  |  |
| 5 | linux-enable-client-handoff | pass | 3671 |  |  |
| 6 | linux-client-sign-in-open | pass | 1900 |  |  |
| 7 | linux-client-sign-in-submit | pass | 1397 |  |  |
| 8 | linux-client-scope-proof | pass | 921 |  |  |
| 9 | linux-owner-return | pass | 2614 |  |  |
