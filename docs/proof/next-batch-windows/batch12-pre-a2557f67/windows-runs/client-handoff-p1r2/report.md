# e2e client-handoff on windows

App a2557f67, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4605 |  |  |
| 2 | setup-start | pass | 569 |  |  |
| 3 | sign-up | pass | 6530 |  |  |
| 4 | client-second-profile | pass | 151 |  |  |
| 5 | enable-client-handoff | pass | 6738 |  |  |
| 6 | client-sign-in-open | pass | 2048 |  |  |
| 7 | client-sign-in-back | pass | 1244 |  |  |
| 8 | client-sign-in-submit | pass | 1063 |  |  |
| 9 | client-scope-proof | pass | 1638 |  |  |
| 10 | owner-return | pass | 3260 |  |  |
