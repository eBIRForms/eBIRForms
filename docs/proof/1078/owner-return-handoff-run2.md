# e2e owner-return-handoff on ios

App 514455be, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11685 |  |  |
| 2 | setup-start | pass | 1705 |  |  |
| 3 | sign-up | pass | 26127 |  |  |
| 4 | client-second-profile | pass | 1199 |  |  |
| 5 | enable-client-handoff | pass | 8295 |  |  |
| 6 | client-sign-in-open | pass | 3625 |  |  |
| 7 | client-sign-in-submit | pass | 4230 |  |  |
| 8 | client-scope-proof | pass | 2721 |  |  |
| 9 | owner-return-first-pin | pass | 5786 |  |  |
