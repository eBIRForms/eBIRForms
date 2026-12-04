# e2e owner-return-handoff on macos

App eab4fd8f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4867 |  |  |
| 2 | setup-start | pass | 587 |  |  |
| 3 | sign-up | pass | 7839 |  |  |
| 4 | client-second-profile | pass | 171 |  |  |
| 5 | enable-client-handoff | pass | 4866 |  |  |
| 6 | client-sign-in-open | pass | 1827 |  |  |
| 7 | client-sign-in-submit | pass | 1254 |  |  |
| 8 | client-scope-proof | pass | 1519 |  |  |
| 9 | owner-return-first-pin | pass | 2924 |  |  |
