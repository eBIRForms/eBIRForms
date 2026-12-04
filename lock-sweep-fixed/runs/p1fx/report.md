# e2e sweep-keyeffects on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5208 |  |  |
| 2 | nav | pass | 3841 |  |  |
| 3 | enter1 | pass | 932 |  |  |
| 4 | enter2 | fail | 1377 | pin-stays | node `owner-lock-page` not found [screenshot](04-enter2/failure.png) |
| 5 | enter3 | fail | 206 | tab1 | target_gone: owner-lock-page [screenshot](05-enter3/failure.png) |
| 6 | enter4 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](06-enter4/failure.png) |
| 7 | enter5 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](07-enter5/failure.png) |
| 8 | enter6 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](08-enter6/failure.png) |
| 9 | enter7 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](09-enter7/failure.png) |
| 10 | enter8 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](10-enter8/failure.png) |
| 11 | space1 | fail | 110 | tab1 | target_gone: owner-lock-page [screenshot](11-space1/failure.png) |
| 12 | space2 | fail | 108 | tab1 | target_gone: owner-lock-page [screenshot](12-space2/failure.png) |
| 13 | space3 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](13-space3/failure.png) |
| 14 | space4 | fail | 171 | tab1 | target_gone: owner-lock-page [screenshot](14-space4/failure.png) |
| 15 | space5 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](15-space5/failure.png) |
| 16 | space6 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](16-space6/failure.png) |
| 17 | space7 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](17-space7/failure.png) |
| 18 | space8 | fail | 109 | tab1 | target_gone: owner-lock-page [screenshot](18-space8/failure.png) |
| 19 | backtab1 | fail | 110 | backtab | target_gone: owner-lock-page [screenshot](19-backtab1/failure.png) |
| 20 | backtab2 | fail | 109 | backtab | target_gone: owner-lock-page [screenshot](20-backtab2/failure.png) |
| 21 | backtab3 | fail | 109 | backtab | target_gone: owner-lock-page [screenshot](21-backtab3/failure.png) |
