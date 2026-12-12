# e2e 1044-server-ending-save on macos

App ca7d7d20, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4656 |  |  |
| 2 | setup-start | pass | 600 |  |  |
| 3 | sign-up | pass | 7700 |  |  |
| 4 | tax-year | pass | 5982 |  |  |
| 5 | profile-facts | pass | 54 |  |  |
| 6 | prepare-queue | pass | 15819 |  |  |
| 7 | queue-return | pass | 1633 |  |  |
| 8 | open-fresh-2551q | pass | 1902 |  |  |
| 9 | type-pending-amount | pass | 3673 |  |  |
| 10 | server-ends-session | pass | 1023 |  |  |
| 11 | gate-over-form | pass | 29987 |  |  |
| 12 | relay-count-unchanged | pass | 0 |  |  |
| 13 | sign-in-again | pass | 3906 |  |  |
| 14 | readback-saved-amount | pass | 2542 |  |  |
