# e2e owner-return-handoff on windows

App 5efbd4e3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4428 |  |  |
| 2 | setup-start | pass | 564 |  |  |
| 3 | sign-up | pass | 6834 |  |  |
| 4 | client-second-profile | pass | 157 |  |  |
| 5 | enable-client-handoff | pass | 6973 |  |  |
| 6 | client-sign-in-open | pass | 2081 |  |  |
| 7 | client-sign-in-submit | pass | 1117 |  |  |
| 8 | client-scope-proof | pass | 1631 |  |  |
| 9 | owner-return-first-pin | pass | 3274 |  |  |
