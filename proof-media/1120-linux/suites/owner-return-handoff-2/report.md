# e2e owner-return-handoff on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5300 |  |  |
| 2 | setup-start | pass | 561 |  |  |
| 3 | sign-up | pass | 10112 |  |  |
| 4 | client-second-profile | pass | 168 |  |  |
| 5 | enable-client-handoff | pass | 3698 |  |  |
| 6 | client-sign-in-open | pass | 1785 |  |  |
| 7 | client-sign-in-submit | pass | 1326 |  |  |
| 8 | client-scope-proof | pass | 919 |  |  |
| 9 | owner-return-first-pin | pass | 2712 |  |  |
