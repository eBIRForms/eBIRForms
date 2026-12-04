# e2e second-account on ios

App c7054724, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 18248 |  |  |
| 2 | setup-a | pass | 634 |  |  |
| 3 | taxpayer-a | pass | 23903 |  |  |
| 4 | sign-out-a | pass | 3866 |  |  |
| 5 | sign-in-b | pass | 10896 |  |  |
| 6 | setup-b | pass | 570 |  |  |
| 7 | taxpayer-b | pass | 24394 |  |  |
| 8 | sign-out-b | pass | 3802 |  |  |
| 9 | sign-in-a-return | pass | 8915 |  |  |
| 10 | a-sees-a-not-b | fail | 151 | s2 `assert context-pill name="Tax profile: $name_a" --screenshot` | node `context-pill` not found [screenshot](10-a-sees-a-not-b/failure.png) |
