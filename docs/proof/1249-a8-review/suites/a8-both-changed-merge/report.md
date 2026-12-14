# e2e a8-both-changed-merge on windows

App 0f30fb04, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5253 |  |  |
| 2 | setup-finish | pass | 1038 |  |  |
| 3 | open-profile | pass | 1466 |  |  |
| 4 | account-moves | pass | 11 |  |  |
| 5 | edit-zip | pass | 5639 |  |  |
| 6 | merge-seen | pass | 4041 |  |  |
