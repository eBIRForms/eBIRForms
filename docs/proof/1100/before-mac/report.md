# e2e lock-typed-amount-proof on macos

App 6645df2e, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4846 |  |  |
| 2 | setup-start | pass | 605 |  |  |
| 3 | sign-up | pass | 7738 |  |  |
| 4 | tax-year | pass | 6475 |  |  |
| 5 | open-2551q | pass | 1994 |  |  |
| 6 | lock-typed-amount-desktop | fail | 18025 | amount-survived | node `fp-frm2551Qv2018:txt15` value: expected "1,234.56", got Some("") [screenshot](06-lock-typed-amount-desktop/failure.png) |
| 7 | lock-typed-amount-ios | not run | 0 |  | lock-typed-amount-desktop failed and the suite needs it |
| 8 | lock-typed-amount-ios-reopen | not run | 0 |  | lock-typed-amount-desktop failed and the suite needs it |
