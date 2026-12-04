# e2e 1044-server-ending-save on ios

App 3bad433a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10916 |  |  |
| 2 | setup-start | pass | 619 |  |  |
| 3 | sign-up | pass | 25466 |  |  |
| 4 | tax-year | pass | 8230 |  |  |
| 5 | profile-facts | pass | 78 |  |  |
| 6 | prepare-queue | pass | 24171 |  |  |
| 7 | queue-return | pass | 2005 |  |  |
| 8 | open-fresh-2551q | pass | 2903 |  |  |
| 9 | type-pending-amount | fail | 1154 | s2 `click fp-nav-2` | target_gone: fp-nav-2 [screenshot](09-type-pending-amount/failure.png) |
| 10 | server-ends-session | not run | 0 |  | type-pending-amount failed and the suite needs it |
| 11 | gate-over-form | not run | 0 |  | type-pending-amount failed and the suite needs it |
| 12 | relay-count-unchanged | not run | 0 |  | type-pending-amount failed and the suite needs it |
| 13 | sign-in-again | not run | 0 |  | type-pending-amount failed and the suite needs it |
| 14 | readback-saved-amount | not run | 0 |  | type-pending-amount failed and the suite needs it |
