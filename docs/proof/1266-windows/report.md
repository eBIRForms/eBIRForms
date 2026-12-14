# e2e a7-copy-state on windows

App e51a290f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5211 |  |  |
| 2 | finish-setup | pass | 622 |  |  |
| 3 | copy-off | pass | 2799 |  |  |
| 4 | copy-setting-on | pass | 19 |  |  |
| 5 | copy-on | pass | 4537 |  |  |
| 6 | copy-setting-waiting | pass | 14 |  |  |
| 7 | copy-waiting | pass | 4013 |  |  |
| 8 | copy-absent-shared-and-test | pass | 5648 |  |  |
