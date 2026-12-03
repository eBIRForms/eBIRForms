# e2e client-handoff on macos

App 947ec58a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4597 |  |  |
| 2 | setup-start | pass | 627 |  |  |
| 3 | sign-up | pass | 8174 |  |  |
| 4 | client-second-profile | pass | 73 |  |  |
| 5 | linux-enable-client-handoff | pass | 4664 |  |  |
| 6 | linux-client-sign-in-open | pass | 2622 |  |  |
| 7 | linux-client-sign-in-submit | pass | 1308 |  |  |
| 8 | linux-client-scope-proof | pass | 1512 |  |  |
| 9 | linux-owner-return | pass | 3752 |  |  |
