# e2e lock1070-row6-suite on ios

App 2c88f160, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-faceid-offer | pass | 10051 |  |  |
| 2 | faceid-offer | pass | 1422 |  |  |
| 3 | seed-profiles | pass | 173 |  |  |
| 4 | enable-client-handoff-db | pass | 4 |  |  |
| 5 | setup-complete | pass | 147 |  |  |
| 6 | lock1070-row6-open-client | fail | 338 | go-home | occluded_by: app-switcher-cover [screenshot](06-lock1070-row6-open-client/failure.png) |
| 7 | client-sign-in-submit | not run | 0 |  | lock1070-row6-open-client failed and the suite needs it |
| 8 | lock1070-row6-faceid-return | not run | 0 |  | lock1070-row6-open-client failed and the suite needs it |
