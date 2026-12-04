# e2e client-handoff on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4416 |  |  |
| 2 | setup-start | pass | 580 |  |  |
| 3 | sign-up | pass | 6652 |  |  |
| 4 | client-second-profile | pass | 145 |  |  |
| 5 | linux-enable-client-handoff | pass | 6836 |  |  |
| 6 | linux-client-sign-in-open | pass | 2006 |  |  |
| 7 | client-sign-in-back | pass | 1272 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1104 |  |  |
| 9 | linux-client-scope-proof | pass | 1737 |  |  |
| 10 | linux-owner-return | pass | 3327 |  |  |
