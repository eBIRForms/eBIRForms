# e2e print-apple on macos

App 6c0fc9ef, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-2551q | pass | 194 |  |  |
| 2 | fill-2551q | pass | 338 |  |  |
| 3 | print-mac-save | pass | 38244 |  |  |
| 4 | print-mac-panel | pass | 3024 |  |  |
| 5 | print-mac-cancel | pass | 95 |  |  |
| 6 | print-mac-cancelled | pass | 962 |  |  |
| 7 | print-ios-sheet | skipped | 0 |  | no desktop variant |
