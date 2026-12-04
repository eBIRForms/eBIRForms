# e2e fixtree-round-suite on windows

App 1cdb1b55, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1964 |  |  |
| 2 | stage1-migration-wait | pass | 1200 |  |  |
| 3 | stage2-first-relaunch-save-window | pass | 17008 |  |  |
| 4 | stage3-second-relaunch | pass | 10505 |  |  |
