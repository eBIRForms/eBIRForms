# e2e 1044-server-ending-save on macos

App d817d6db, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4628 |  |  |
| 2 | setup-start | pass | 594 |  |  |
| 3 | sign-up | pass | 7545 |  |  |
| 4 | tax-year | pass | 6032 |  |  |
| 5 | profile-facts | pass | 67 |  |  |
| 6 | prepare-queue | pass | 15715 |  |  |
| 7 | queue-return | pass | 1623 |  |  |
| 8 | open-fresh-2551q | pass | 1857 |  |  |
| 9 | type-pending-amount | pass | 3598 |  |  |
| 10 | server-ends-session | pass | 1019 |  |  |
| 11 | gate-over-form | pass | 31009 |  |  |
| 12 | relay-count-unchanged | pass | 0 |  |  |
| 13 | sign-in-again | pass | 3914 |  |  |
| 14 | readback-saved-amount | pass | 2574 |  |  |
