# e2e owner-return-handoff on ios

App eab4fd8f, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9160 |  |  |
| 2 | setup-start | pass | 558 |  |  |
| 3 | sign-up | pass | 22877 |  |  |
| 4 | client-second-profile | pass | 164 |  |  |
| 5 | enable-client-handoff | pass | 5278 |  |  |
| 6 | client-sign-in-open | pass | 2483 |  |  |
| 7 | client-sign-in-submit | pass | 2559 |  |  |
| 8 | client-scope-proof | pass | 1544 |  |  |
| 9 | owner-return-first-pin | pass | 4356 |  |  |
