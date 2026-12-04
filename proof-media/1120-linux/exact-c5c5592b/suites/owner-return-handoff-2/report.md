# e2e owner-return-handoff on linux

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5239 |  |  |
| 2 | setup-start | pass | 565 |  |  |
| 3 | sign-up | pass | 10126 |  |  |
| 4 | client-second-profile | pass | 159 |  |  |
| 5 | enable-client-handoff | pass | 3678 |  |  |
| 6 | client-sign-in-open | pass | 1779 |  |  |
| 7 | client-sign-in-submit | pass | 1393 |  |  |
| 8 | client-scope-proof | pass | 948 |  |  |
| 9 | owner-return-first-pin | pass | 2692 |  |  |
