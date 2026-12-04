# e2e client-handoff on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 6760 |  |  |
| 2 | setup-start | pass | 895 |  |  |
| 3 | sign-up | pass | 9232 |  |  |
| 4 | client-second-profile | pass | 832 |  |  |
| 5 | enable-client-handoff | pass | 7149 |  |  |
| 6 | client-sign-in-open | pass | 2239 |  |  |
| 7 | client-sign-in-back | pass | 1869 |  |  |
| 8 | client-sign-in-submit | pass | 1121 |  |  |
| 9 | client-scope-proof | pass | 1860 |  |  |
| 10 | owner-return | pass | 3145 |  |  |
