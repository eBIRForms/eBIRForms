# e2e 1044-server-ending-save on macos

App 7ef80238, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 6099 |  |  |
| 2 | setup-start | pass | 614 |  |  |
| 3 | sign-up | pass | 8355 |  |  |
| 4 | tax-year | pass | 6705 |  |  |
| 5 | profile-facts | pass | 75 |  |  |
| 6 | prepare-queue | pass | 15979 |  |  |
| 7 | queue-return | pass | 1625 |  |  |
| 8 | open-fresh-2551q | pass | 1897 |  |  |
| 9 | type-pending-amount | pass | 3732 |  |  |
| 10 | server-ends-session | pass | 1022 |  |  |
| 11 | gate-over-form | pass | 32506 |  |  |
