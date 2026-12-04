# e2e helpdesk-proof-upgrade-suite on ios

App 5efbd4e3, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 8147 |  |  |
| 2 | legacy-unlock-one-pin | pass | 3554 |  |  |
| 3 | terminate-relaunch | pass | 11486 |  |  |
| 4 | relaunch-owner-admin | pass | 3544 |  |  |
| 5 | helpdesk-proof-admin-ios | pass | 7990 |  |  |
| 6 | seed-client | pass | 1100 |  |  |
| 7 | enable-client-handoff | pass | 3130 |  |  |
| 8 | client-sign-in-open | pass | 3659 |  |  |
| 9 | client-sign-in-submit | pass | 4341 |  |  |
| 10 | client-scope-proof | pass | 2693 |  |  |
| 11 | wrong-admin-proof | pass | 3400 |  |  |
| 12 | wrong-admin-refused-owner-return | pass | 7388 |  |  |
| 13 | faceid-enroll | pass | 1679 |  |  |
| 14 | faceid-owner-proof | pass | 9642 |  |  |
