# e2e client-handoff on macos

App eab4fd8f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4914 |  |  |
| 2 | setup-start | pass | 582 |  |  |
| 3 | sign-up | pass | 8051 |  |  |
| 4 | client-second-profile | pass | 171 |  |  |
| 5 | enable-client-handoff | pass | 5015 |  |  |
| 6 | client-sign-in-open | pass | 1896 |  |  |
| 7 | client-sign-in-back | pass | 1235 |  |  |
| 8 | client-sign-in-submit | pass | 1370 |  |  |
| 9 | client-scope-proof | pass | 1533 |  |  |
| 10 | owner-return | pass | 3341 |  |  |
