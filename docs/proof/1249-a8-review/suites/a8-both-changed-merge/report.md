# e2e a8-both-changed-merge on windows

App 1bf88457, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5498 |  |  |
| 2 | setup-finish | pass | 2005 |  |  |
| 3 | open-profile | pass | 1937 |  |  |
| 4 | account-moves | pass | 8 |  |  |
| 5 | edit-zip | pass | 6138 |  |  |
| 6 | merge-seen | pass | 5795 |  |  |
