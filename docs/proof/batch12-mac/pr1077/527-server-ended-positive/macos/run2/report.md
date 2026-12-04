# e2e 527-server-ended-positive on macos

App c80cebbc, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4753 |  |  |
| 2 | setup-start | pass | 637 |  |  |
| 3 | sign-up | pass | 8019 |  |  |
| 4 | tax-year | pass | 6557 |  |  |
| 5 | profile-facts | pass | 89 |  |  |
| 6 | open-2551q | pass | 1951 |  |  |
| 7 | prepare-queue | pass | 16339 |  |  |
| 8 | queue-return | pass | 1451 |  |  |
| 9 | positive-send-arrives | pass | 0 |  |  |
