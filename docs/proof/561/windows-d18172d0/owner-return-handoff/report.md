# e2e owner-return-handoff on windows

App d18172d0, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4484 |  |  |
| 2 | setup-start | pass | 614 |  |  |
| 3 | sign-up | skipped | 0 |  | no desktop variant |
| 4 | client-second-profile | fail | 61 | seed-owner-pin | profile.save requires args.name when the taxpayer does not exist |
| 5 | enable-client-handoff | not run | 0 |  | client-second-profile failed and the suite needs it |
| 6 | client-sign-in-open | not run | 0 |  | client-second-profile failed and the suite needs it |
| 7 | client-sign-in-submit | not run | 0 |  | client-second-profile failed and the suite needs it |
| 8 | client-scope-proof | not run | 0 |  | client-second-profile failed and the suite needs it |
| 9 | owner-return-first-pin | not run | 0 |  | client-second-profile failed and the suite needs it |
