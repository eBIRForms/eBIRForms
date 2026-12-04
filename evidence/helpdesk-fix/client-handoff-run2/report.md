# e2e client-handoff on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4569 |  |  |
| 2 | setup-start | pass | 626 |  |  |
| 3 | sign-up | pass | 6898 |  |  |
| 4 | client-second-profile | pass | 197 |  |  |
| 5 | linux-enable-client-handoff | pass | 6965 |  |  |
| 6 | linux-client-sign-in-open | pass | 2111 |  |  |
| 7 | client-sign-in-back | pass | 1279 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1099 |  |  |
| 9 | linux-client-scope-proof | pass | 1676 |  |  |
| 10 | linux-owner-return | pass | 3368 |  |  |
