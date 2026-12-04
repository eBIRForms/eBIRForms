# e2e owner-return-handoff on windows

App a2557f67, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4601 |  |  |
| 2 | setup-start | pass | 577 |  |  |
| 3 | sign-up | pass | 6700 |  |  |
| 4 | client-second-profile | pass | 154 |  |  |
| 5 | enable-client-handoff | pass | 6717 |  |  |
| 6 | client-sign-in-open | pass | 2062 |  |  |
| 7 | client-sign-in-submit | pass | 1099 |  |  |
| 8 | client-scope-proof | pass | 1655 |  |  |
| 9 | owner-return-first-pin | pass | 3211 |  |  |
