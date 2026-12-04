# e2e owner-return-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5225 |  |  |
| 2 | setup-start | pass | 547 |  |  |
| 3 | sign-up | pass | 10008 |  |  |
| 4 | client-second-profile | pass | 155 |  |  |
| 5 | enable-client-handoff | pass | 3689 |  |  |
| 6 | client-sign-in-open | pass | 1827 |  |  |
| 7 | client-sign-in-submit | pass | 1405 |  |  |
| 8 | client-scope-proof | pass | 992 |  |  |
| 9 | owner-return-first-pin | pass | 2679 |  |  |
