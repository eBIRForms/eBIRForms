# e2e second-account on ios

App 6cad6883, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 12866 |  |  |
| 2 | setup-a | pass | 700 |  |  |
| 3 | taxpayer-a | pass | 25665 |  |  |
| 4 | sign-out-a | pass | 5159 |  |  |
| 5 | sign-in-b | pass | 11938 |  |  |
| 6 | setup-b | pass | 656 |  |  |
| 7 | taxpayer-b | pass | 25135 |  |  |
| 8 | sign-out-b | pass | 3968 |  |  |
| 9 | sign-in-a-return | pass | 9299 |  |  |
| 10 | a-sees-a-not-b | fail | 176 | s2 `assert context-pill name="Tax profile: $name_a" --screenshot` | node `context-pill` not found [screenshot](10-a-sees-a-not-b/failure.png) |
