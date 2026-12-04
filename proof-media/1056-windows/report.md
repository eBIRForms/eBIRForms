# e2e client-handoff on windows

App a8801f0f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4595 |  |  |
| 2 | setup-start | pass | 578 |  |  |
| 3 | sign-up | pass | 6693 |  |  |
| 4 | client-second-profile | pass | 162 |  |  |
| 5 | linux-enable-client-handoff | pass | 6859 |  |  |
| 6 | linux-client-sign-in-open | pass | 2170 |  |  |
| 7 | client-sign-in-back | pass | 1270 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1171 |  |  |
| 9 | linux-client-scope-proof | pass | 1650 |  |  |
| 10 | linux-owner-return | pass | 3189 |  |  |
