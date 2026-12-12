# e2e 1044-server-ending-save on macos

App bd70dad3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4753 |  |  |
| 2 | setup-start | pass | 572 |  |  |
| 3 | sign-up | pass | 7519 |  |  |
| 4 | tax-year | pass | 6035 |  |  |
| 5 | profile-facts | pass | 69 |  |  |
| 6 | prepare-queue | pass | 15662 |  |  |
| 7 | queue-return | pass | 1602 |  |  |
| 8 | open-fresh-2551q | pass | 1880 |  |  |
| 9 | type-pending-amount | pass | 3655 |  |  |
| 10 | server-ends-session | pass | 1018 |  |  |
| 11 | gate-over-form | pass | 30987 |  |  |
| 12 | relay-count-unchanged | pass | 0 |  |  |
| 13 | sign-in-again | pass | 3876 |  |  |
| 14 | readback-saved-amount | pass | 2755 |  |  |
