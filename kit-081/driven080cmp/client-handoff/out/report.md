# e2e client-handoff on windows

App c7054724, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5540 |  |  |
| 2 | setup-start | pass | 596 |  |  |
| 3 | sign-up | skipped | 0 |  | no desktop variant |
| 4 | client-second-profile | fail | 277 | seed-owner-pin | profile.save requires args.name when the taxpayer does not exist |
| 5 | linux-enable-client-handoff | not run | 0 |  | client-second-profile failed and the suite needs it |
| 6 | linux-client-sign-in-open | not run | 0 |  | client-second-profile failed and the suite needs it |
| 7 | client-sign-in-back | not run | 0 |  | client-second-profile failed and the suite needs it |
| 8 | linux-client-sign-in-submit | not run | 0 |  | client-second-profile failed and the suite needs it |
| 9 | linux-client-scope-proof | not run | 0 |  | client-second-profile failed and the suite needs it |
| 10 | linux-owner-return | not run | 0 |  | client-second-profile failed and the suite needs it |
