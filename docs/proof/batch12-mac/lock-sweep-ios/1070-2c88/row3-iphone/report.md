# e2e lock1070-row3-suite on ios

App 2c88f160, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11103 |  |  |
| 2 | seed-profiles | pass | 599 |  |  |
| 3 | enable-client-handoff-db | pass | 4 |  |  |
| 4 | setup-complete | pass | 162 |  |  |
| 5 | lock1070-row3-open-client | pass | 35292 |  |  |
| 6 | client-sign-in-submit | pass | 2989 |  |  |
| 7 | lock1070-row3-after-client | pass | 38519 |  |  |
