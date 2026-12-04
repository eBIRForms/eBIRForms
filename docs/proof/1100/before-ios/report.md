# e2e lock-typed-amount-proof on ios

App 6645df2e, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 18542 |  |  |
| 2 | setup-start | pass | 1794 |  |  |
| 3 | sign-up | pass | 24387 |  |  |
| 4 | tax-year | pass | 13595 |  |  |
| 5 | open-2551q | pass | 3404 |  |  |
| 6 | lock-typed-amount-desktop | skipped | 0 |  | no phone variant |
| 7 | lock-typed-amount-ios | pass | 34537 |  |  |
| 8 | lock-typed-amount-ios-reopen | fail | 4403 | amount-survived | node `fp-frm2551Qv2018:txt15` value: expected "1,234.56", got Some("") [screenshot](08-lock-typed-amount-ios-reopen/failure.png) |
