# e2e sweep-keys on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5500 |  |  |
| 2 | nav | pass | 3437 |  |  |
| 3 | tab1 | fail | 482 | dump | node `zz-focus-dump` not found [screenshot](03-tab1/failure.png) |
| 4 | tab2 | fail | 436 | dump | node `zz-focus-dump` not found [screenshot](04-tab2/failure.png) |
| 5 | tab3 | fail | 443 | dump | node `zz-focus-dump` not found [screenshot](05-tab3/failure.png) |
| 6 | tab4 | fail | 440 | dump | node `zz-focus-dump` not found [screenshot](06-tab4/failure.png) |
| 7 | tab5 | fail | 448 | dump | node `zz-focus-dump` not found [screenshot](07-tab5/failure.png) |
| 8 | tab6 | fail | 447 | dump | node `zz-focus-dump` not found [screenshot](08-tab6/failure.png) |
| 9 | tab7 | fail | 451 | dump | node `zz-focus-dump` not found [screenshot](09-tab7/failure.png) |
| 10 | tab8 | fail | 443 | dump | node `zz-focus-dump` not found [screenshot](10-tab8/failure.png) |
