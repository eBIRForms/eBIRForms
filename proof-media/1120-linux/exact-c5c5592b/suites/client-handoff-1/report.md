# e2e client-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5242 |  |  |
| 2 | setup-start | pass | 568 |  |  |
| 3 | sign-up | pass | 9918 |  |  |
| 4 | client-second-profile | pass | 150 |  |  |
| 5 | linux-enable-client-handoff | pass | 3701 |  |  |
| 6 | linux-client-sign-in-open | pass | 1921 |  |  |
| 7 | client-sign-in-back | pass | 1020 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1276 |  |  |
| 9 | linux-client-scope-proof | pass | 919 |  |  |
| 10 | linux-owner-return | pass | 2662 |  |  |
