# e2e print-mac-guards on macos

App 6c0fc9ef, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5244 |  |  |
| 2 | setup-2551q | pass | 198 |  |  |
| 3 | fill-2551q | pass | 292 |  |  |
| 4 | print-mac-double-present | pass | 4217 |  |  |
| 5 | print-mac-cancel | pass | 120 |  |  |
| 6 | print-mac-panel-absent-after-cancel | pass | 109 |  |  |
| 7 | print-mac-lock-dismiss | pass | 3046 |  |  |
| 8 | print-mac-panel-absent-after-lock | pass | 77 |  |  |
