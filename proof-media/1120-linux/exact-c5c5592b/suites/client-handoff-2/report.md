# e2e client-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5216 |  |  |
| 2 | setup-start | pass | 489 |  |  |
| 3 | sign-up | pass | 10050 |  |  |
| 4 | client-second-profile | pass | 131 |  |  |
| 5 | linux-enable-client-handoff | pass | 3975 |  |  |
| 6 | linux-client-sign-in-open | pass | 1836 |  |  |
| 7 | client-sign-in-back | pass | 998 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1348 |  |  |
| 9 | linux-client-scope-proof | pass | 918 |  |  |
| 10 | linux-owner-return | pass | 2680 |  |  |
