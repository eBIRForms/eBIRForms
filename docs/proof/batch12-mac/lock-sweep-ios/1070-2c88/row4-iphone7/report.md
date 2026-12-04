# e2e lock1070-row4-suite on ios

App 2c88f160, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11687 |  |  |
| 2 | seed-profiles | pass | 219 |  |  |
| 3 | enable-client-handoff-db | pass | 4 |  |  |
| 4 | setup-complete | pass | 172 |  |  |
| 5 | lock1070-row4-open-client | pass | 35339 |  |  |
| 6 | lock1070-row4-back-owner | pass | 605 |  |  |
| 7 | lock1070-row4-owner-unlock | pass | 2006 |  |  |
