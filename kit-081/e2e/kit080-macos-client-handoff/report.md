# e2e client-handoff on macos

App c7054724, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4819 |  |  |
| 2 | setup-start | pass | 608 |  |  |
| 3 | sign-up | pass | 8109 |  |  |
| 4 | client-second-profile | pass | 163 |  |  |
| 5 | linux-enable-client-handoff | pass | 5107 |  |  |
| 6 | linux-client-sign-in-open | pass | 2116 |  |  |
| 7 | client-sign-in-back | pass | 1355 |  |  |
| 8 | linux-client-sign-in-submit | pass | 1394 |  |  |
| 9 | linux-client-scope-proof | pass | 1644 |  |  |
| 10 | linux-owner-return | pass | 3387 |  |  |
