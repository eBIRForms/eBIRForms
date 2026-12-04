# e2e client-handoff on ios

App eab4fd8f, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 8995 |  |  |
| 2 | setup-start | pass | 588 |  |  |
| 3 | sign-up | skipped | 0 |  | no phone variant |
| 4 | client-second-profile | fail | 64 | seed-owner-pin | profile.save requires args.name when the taxpayer does not exist |
| 5 | enable-client-handoff | not run | 0 |  | client-second-profile failed and the suite needs it |
| 6 | client-sign-in-open | not run | 0 |  | client-second-profile failed and the suite needs it |
| 7 | client-sign-in-back | not run | 0 |  | client-second-profile failed and the suite needs it |
| 8 | client-sign-in-submit | not run | 0 |  | client-second-profile failed and the suite needs it |
| 9 | client-scope-proof | not run | 0 |  | client-second-profile failed and the suite needs it |
| 10 | owner-return | not run | 0 |  | client-second-profile failed and the suite needs it |
