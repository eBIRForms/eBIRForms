# e2e client-handoff on macos

App 6cad6883, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4790 |  |  |
| 2 | setup-start | pass | 607 |  |  |
| 3 | sign-up | pass | 8477 |  |  |
| 4 | client-second-profile | pass | 188 |  |  |
| 5 | linux-enable-client-handoff | pass | 4839 |  |  |
| 6 | linux-client-sign-in-open | pass | 1911 |  |  |
| 7 | client-sign-in-back | pass | 1248 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1284 |  |  |
| 9 | linux-client-scope-proof | pass | 1644 |  |  |
| 10 | linux-owner-return | pass | 3406 |  |  |
