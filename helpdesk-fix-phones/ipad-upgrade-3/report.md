# e2e helpdesk-proof-upgrade-suite on ios

App 5efbd4e3, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 9836 |  |  |
| 2 | legacy-unlock-one-pin | pass | 3974 |  |  |
| 3 | terminate-relaunch | pass | 16207 |  |  |
| 4 | relaunch-owner-admin | pass | 3760 |  |  |
| 5 | helpdesk-proof-admin-ios | pass | 7025 |  |  |
| 6 | seed-client | pass | 1111 |  |  |
| 7 | enable-client-handoff | pass | 2666 |  |  |
| 8 | client-sign-in-open | pass | 3646 |  |  |
| 9 | client-sign-in-submit | pass | 4404 |  |  |
| 10 | client-scope-proof | pass | 2794 |  |  |
| 11 | wrong-admin-proof | pass | 3330 |  |  |
| 12 | wrong-admin-refused-owner-return | pass | 7310 |  |  |
| 13 | faceid-enroll | pass | 1398 |  |  |
| 14 | faceid-owner-proof | pass | 10556 |  |  |
