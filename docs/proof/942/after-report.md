# e2e client-handoff on linux

App 4129e7bd, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5272 |  |  |
| 2 | setup-start | pass | 581 |  |  |
| 3 | sign-up | pass | 10069 |  |  |
| 4 | client-second-profile | pass | 71 |  |  |
| 5 | linux-enable-client-handoff | pass | 3623 |  |  |
| 6 | linux-client-sign-in-open | pass | 1882 |  |  |
| 7 | linux-client-sign-in-submit | pass | 1402 |  |  |
| 8 | linux-client-scope-proof | pass | 924 |  |  |
| 9 | linux-owner-return | pass | 3098 |  |  |
