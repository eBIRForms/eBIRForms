# e2e android-native-print-suite on android

App 6c0fc9ef, gpui-agent-cli unknown, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, system.background, system.foreground, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 24008 |  |  |
| 2 | setup-2307 | pass | 3284 |  |  |
| 3 | android-native-print-open | pass | 7684 |  |  |
| 4 | android-native-print-shown-cancel | pass | 2830 |  |  |
| 5 | android-native-print-cancel-ended | pass | 2339 |  |  |
| 6 | android-native-print-cancel-not-shown | pass | 2214 |  |  |
| 7 | android-native-print-open-again | pass | 4482 |  |  |
| 8 | android-native-print-shown-again | pass | 2337 |  |  |
| 9 | android-native-print-replace | pass | 3124 |  |  |
| 10 | android-native-print-replaced | pass | 3574 |  |  |
| 11 | android-native-print-one-shown-leave | pass | 2263 |  |  |
| 12 | android-native-print-leave-ended | pass | 2349 |  |  |
| 13 | android-native-print-leave-not-shown | pass | 2249 |  |  |
