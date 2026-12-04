# e2e client-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5280 |  |  |
| 2 | setup-start | pass | 574 |  |  |
| 3 | sign-up | pass | 9971 |  |  |
| 4 | client-second-profile | pass | 138 |  |  |
| 5 | linux-enable-client-handoff | pass | 3699 |  |  |
| 6 | linux-client-sign-in-open | pass | 1818 |  |  |
| 7 | client-sign-in-back | pass | 1024 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1313 |  |  |
| 9 | linux-client-scope-proof | pass | 932 |  |  |
| 10 | linux-owner-return | pass | 2609 |  |  |
