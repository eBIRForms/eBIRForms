# e2e pin-reset-client-b52-suite on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4532 |  |  |
| 2 | setup-start | pass | 554 |  |  |
| 3 | sign-up | pass | 6725 |  |  |
| 4 | client-second-profile | pass | 171 |  |  |
| 5 | windows-enable-client-handoff | pass | 6828 |  |  |
| 6 | windows-client-sign-in-open | pass | 2094 |  |  |
| 7 | client-sign-in-submit | pass | 1166 |  |  |
| 8 | client-scope-proof | pass | 1697 |  |  |
| 9 | pin-reset-client-inside-proof | pass | 277 |  |  |
| 10 | client-pin-reset-verbs | pass | 144 |  |  |
| 11 | pin-reset-client-lock-proof | pass | 3342 |  |  |
| 12 | client-sign-in-again | pass | 1143 |  |  |
| 13 | client-scope-again | pass | 1669 |  |  |
| 14 | pin-reset-owner-return-proof | pass | 3489 |  |  |
