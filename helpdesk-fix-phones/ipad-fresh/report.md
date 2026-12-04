# e2e helpdesk-proof-fresh-suite on ios

App 5efbd4e3, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 13220 |  |  |
| 2 | setup-helpdesk | pass | 4704 |  |  |
| 3 | seed-client | pass | 1082 |  |  |
| 4 | terminate-relaunch | pass | 15855 |  |  |
| 5 | relaunch-owner-admin | pass | 3806 |  |  |
| 6 | helpdesk-proof-admin-ios | pass | 6852 |  |  |
| 7 | enable-client-handoff | pass | 2618 |  |  |
| 8 | client-sign-in-open | pass | 3463 |  |  |
| 9 | client-sign-in-submit | pass | 4267 |  |  |
| 10 | client-scope-proof | pass | 2747 |  |  |
| 11 | wrong-admin-proof | pass | 3155 |  |  |
| 12 | wrong-admin-refused-owner-return | pass | 7263 |  |  |
