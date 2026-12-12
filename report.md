# e2e accounts-927-second on android

App bd2e5a36, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, system.background, system.foreground, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11611 |  |  |
| 2 | setup-start | pass | 3598 |  |  |
| 3 | sign-up | fail | 8047 | s8 | occluded_by: software keyboard (a press on `node 864` at (205.90475, 741.5238) lands on a key; hide the keyboard or scroll the target above it first) [screenshot](03-sign-up/failure.png) |
| 4 | sign-out-a | not run | 0 |  | sign-up failed and the suite needs it |
| 5 | account-b-sign-in | not run | 0 |  | sign-up failed and the suite needs it |
| 6 | setup-start-b | not run | 0 |  | sign-up failed and the suite needs it |
| 7 | sign-up-b | not run | 0 |  | sign-up failed and the suite needs it |
| 8 | sign-out-b | not run | 0 |  | sign-up failed and the suite needs it |
| 9 | account-a-return | not run | 0 |  | sign-up failed and the suite needs it |
| 10 | account-a-data | not run | 0 |  | sign-up failed and the suite needs it |
