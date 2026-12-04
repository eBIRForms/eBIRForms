# e2e lock-typed-amount-proof on ios

App b4cb3ba0, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 14307 |  |  |
| 2 | setup-start | pass | 1847 |  |  |
| 3 | sign-up | pass | 24297 |  |  |
| 4 | tax-year | pass | 15353 |  |  |
| 5 | open-2551q | pass | 3542 |  |  |
| 6 | lock-typed-amount-desktop | skipped | 0 |  | no phone variant |
| 7 | lock-typed-amount-ios | pass | 29466 |  |  |
| 8 | lock-typed-amount-ios-reopen | pass | 4275 |  |  |
