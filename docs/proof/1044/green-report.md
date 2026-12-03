# e2e 1044-server-ending-save on macos

App af1278f4, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4660 |  |  |
| 2 | setup-start | pass | 587 |  |  |
| 3 | sign-up | pass | 7900 |  |  |
| 4 | tax-year | pass | 6514 |  |  |
| 5 | profile-facts | pass | 101 |  |  |
| 6 | prepare-queue | pass | 16472 |  |  |
| 7 | queue-return | pass | 1691 |  |  |
| 8 | open-fresh-2551q | pass | 2366 |  |  |
| 9 | type-pending-amount | pass | 3660 |  |  |
| 10 | server-ends-session | pass | 2057 |  |  |
| 11 | gate-over-form | pass | 27665 |  |  |
