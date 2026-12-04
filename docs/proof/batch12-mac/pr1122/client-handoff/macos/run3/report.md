# e2e client-handoff on macos

App eab4fd8f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4853 |  |  |
| 2 | setup-start | pass | 599 |  |  |
| 3 | sign-up | pass | 8362 |  |  |
| 4 | client-second-profile | pass | 158 |  |  |
| 5 | enable-client-handoff | pass | 4774 |  |  |
| 6 | client-sign-in-open | pass | 1961 |  |  |
| 7 | client-sign-in-back | pass | 1294 |  |  |
| 8 | client-sign-in-submit | pass | 1391 |  |  |
| 9 | client-scope-proof | pass | 1522 |  |  |
| 10 | owner-return | pass | 3431 |  |  |
