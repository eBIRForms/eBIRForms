# e2e 527-server-ended-positive on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4659 |  |  |
| 2 | setup-start | pass | 554 |  |  |
| 3 | sign-up | pass | 6622 |  |  |
| 4 | tax-year | pass | 3596 |  |  |
| 5 | profile-facts | pass | 71 |  |  |
| 6 | open-2551q | pass | 2059 |  |  |
| 7 | prepare-queue | pass | 17281 |  |  |
| 8 | queue-return | pass | 1309 |  |  |
| 9 | positive-send-arrives | pass | 1 |  |  |
