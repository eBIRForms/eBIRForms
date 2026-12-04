# e2e owner-return-handoff on linux

App a8cef777, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5244 |  |  |
| 2 | setup-start | pass | 480 |  |  |
| 3 | sign-up | pass | 10061 |  |  |
| 4 | client-second-profile | pass | 131 |  |  |
| 5 | enable-client-handoff | pass | 3687 |  |  |
| 6 | client-sign-in-open | pass | 1935 |  |  |
| 7 | client-sign-in-submit | pass | 1536 |  |  |
| 8 | client-scope-proof | pass | 1060 |  |  |
| 9 | owner-return-first-pin | pass | 2819 |  |  |
