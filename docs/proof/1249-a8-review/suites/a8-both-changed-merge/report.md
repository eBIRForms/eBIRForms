# e2e a8-both-changed-merge on windows

App 8d71c596, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5286 |  |  |
| 2 | setup-finish | pass | 1210 |  |  |
| 3 | open-profile | pass | 1452 |  |  |
| 4 | account-moves | pass | 12 |  |  |
| 5 | edit-zip | pass | 5340 |  |  |
| 6 | merge-seen | pass | 3678 |  |  |
