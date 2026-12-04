# e2e 1044-server-ending-save on macos

App 65ef1961, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4901 |  |  |
| 2 | setup-start | pass | 619 |  |  |
| 3 | sign-up | pass | 7825 |  |  |
| 4 | tax-year | pass | 6652 |  |  |
| 5 | profile-facts | pass | 78 |  |  |
| 6 | prepare-queue | pass | 16548 |  |  |
| 7 | queue-return | pass | 1611 |  |  |
| 8 | open-fresh-2551q | pass | 1866 |  |  |
| 9 | type-pending-amount | pass | 3623 |  |  |
| 10 | server-ends-session | pass | 1025 |  |  |
| 11 | gate-over-form | pass | 29187 |  |  |
| 12 | relay-count-unchanged | pass | 0 |  |  |
| 13 | sign-in-again | pass | 3764 |  |  |
| 14 | readback-saved-amount | pass | 2580 |  |  |
