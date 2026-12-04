# e2e helpdesk-proof-fresh-suite on ios

App 5efbd4e3, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12566 |  |  |
| 2 | setup-helpdesk | pass | 5002 |  |  |
| 3 | seed-client | pass | 1452 |  |  |
| 4 | terminate-relaunch | pass | 11638 |  |  |
| 5 | relaunch-owner-admin | pass | 3528 |  |  |
| 6 | helpdesk-proof-admin-ios | pass | 7813 |  |  |
| 7 | enable-client-handoff | pass | 3067 |  |  |
| 8 | client-sign-in-open | pass | 4180 |  |  |
| 9 | client-sign-in-submit | pass | 4219 |  |  |
| 10 | client-scope-proof | pass | 2817 |  |  |
| 11 | wrong-admin-proof | pass | 3502 |  |  |
| 12 | wrong-admin-refused-owner-return | pass | 7402 |  |  |
