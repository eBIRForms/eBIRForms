# e2e owner-return-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5407 |  |  |
| 2 | setup-start | pass | 574 |  |  |
| 3 | sign-up | pass | 10339 |  |  |
| 4 | client-second-profile | pass | 149 |  |  |
| 5 | enable-client-handoff | pass | 3662 |  |  |
| 6 | client-sign-in-open | pass | 1883 |  |  |
| 7 | client-sign-in-submit | pass | 1468 |  |  |
| 8 | client-scope-proof | pass | 937 |  |  |
| 9 | owner-return-first-pin | pass | 2789 |  |  |
