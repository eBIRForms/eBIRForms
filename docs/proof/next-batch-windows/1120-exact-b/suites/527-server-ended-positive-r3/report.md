# e2e 527-server-ended-positive on windows

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4703 |  |  |
| 2 | setup-start | pass | 675 |  |  |
| 3 | sign-up | pass | 6716 |  |  |
| 4 | tax-year | pass | 3648 |  |  |
| 5 | profile-facts | pass | 92 |  |  |
| 6 | open-2551q | pass | 1919 |  |  |
| 7 | prepare-queue | pass | 17605 |  |  |
| 8 | queue-return | pass | 1337 |  |  |
| 9 | positive-send-arrives | pass | 1 |  |  |
