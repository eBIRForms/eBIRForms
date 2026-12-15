# e2e a8-both-changed-merge on windows

App 670c7109, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5046 |  |  |
| 2 | setup-finish | pass | 1251 |  |  |
| 3 | open-profile | pass | 1582 |  |  |
| 4 | account-moves | pass | 13 |  |  |
| 5 | edit-zip | pass | 5667 |  |  |
| 6 | merge-seen | pass | 3741 |  |  |
