# e2e lock1070-row6-suite on ios

App 2c88f160, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-faceid-offer | pass | 10584 |  |  |
| 2 | faceid-offer | pass | 1711 |  |  |
| 3 | seed-profiles | pass | 207 |  |  |
| 4 | enable-client-handoff-db | pass | 5 |  |  |
| 5 | setup-complete | pass | 257 |  |  |
| 6 | lock1070-row6-open-client | pass | 3413 |  |  |
| 7 | client-sign-in-submit | pass | 3294 |  |  |
| 8 | lock1070-row6-faceid-return | fail | 34675 | faceid-first-proof | target_gone: lock-biometric [screenshot](08-lock1070-row6-faceid-return/failure.png) |
