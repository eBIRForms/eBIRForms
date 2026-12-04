# e2e client-handoff on macos

App eab4fd8f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4856 |  |  |
| 2 | setup-start | pass | 1577 |  |  |
| 3 | sign-up | pass | 8003 |  |  |
| 4 | client-second-profile | pass | 153 |  |  |
| 5 | enable-client-handoff | pass | 4787 |  |  |
| 6 | client-sign-in-open | pass | 1984 |  |  |
| 7 | client-sign-in-back | pass | 1220 |  |  |
| 8 | client-sign-in-submit | pass | 1358 |  |  |
| 9 | client-scope-proof | pass | 1518 |  |  |
| 10 | owner-return | pass | 3643 |  |  |
