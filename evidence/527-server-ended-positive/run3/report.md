# e2e 527-server-ended-positive on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4479 |  |  |
| 2 | setup-start | pass | 545 |  |  |
| 3 | sign-up | pass | 6658 |  |  |
| 4 | tax-year | pass | 3552 |  |  |
| 5 | profile-facts | pass | 68 |  |  |
| 6 | open-2551q | pass | 1992 |  |  |
| 7 | prepare-queue | pass | 17457 |  |  |
| 8 | queue-return | pass | 1331 |  |  |
| 9 | positive-send-arrives | pass | 1 |  |  |
