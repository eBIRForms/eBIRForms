# e2e android-native-print-suite on android

App 75d11240, gpui-agent-cli unknown, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, system.background, system.foreground, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 32829 |  |  |
| 2 | setup-2307 | pass | 22335 |  |  |
| 3 | android-native-print-open | pass | 24574 |  |  |
| 4 | android-native-print-shown-cancel | pass | 22220 |  |  |
| 5 | android-native-print-cancel-ended | pass | 22401 |  |  |
| 6 | android-native-print-cancel-not-shown | pass | 22148 |  |  |
| 7 | android-native-print-open-again | pass | 23507 |  |  |
| 8 | android-native-print-shown-again | pass | 22130 |  |  |
| 9 | android-native-print-replace | pass | 22557 |  |  |
| 10 | android-native-print-replaced | pass | 22630 |  |  |
| 11 | android-native-print-one-shown-leave | pass | 22325 |  |  |
| 12 | android-native-print-leave-ended | pass | 22406 |  |  |
| 13 | android-native-print-leave-not-shown | pass | 22152 |  |  |
