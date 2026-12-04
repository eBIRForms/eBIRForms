# e2e lock-typed-amount-proof on macos

App b4cb3ba0, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4965 |  |  |
| 2 | setup-start | pass | 831 |  |  |
| 3 | sign-up | pass | 7825 |  |  |
| 4 | tax-year | pass | 6464 |  |  |
| 5 | open-2551q | pass | 2003 |  |  |
| 6 | lock-typed-amount-desktop | pass | 16298 |  |  |
| 7 | lock-typed-amount-ios | skipped | 0 |  | no desktop variant |
| 8 | lock-typed-amount-ios-reopen | skipped | 0 |  | no desktop variant |
