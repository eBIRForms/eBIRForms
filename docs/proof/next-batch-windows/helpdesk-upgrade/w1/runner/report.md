# e2e w1-suite on windows

App 6c7d7012, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1918 |  |  |
| 2 | w1-first-run-proof | pass | 5500 |  |  |
| 3 | w1-relaunch-to-signin | fail | 23409 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](03-w1-relaunch-to-signin/failure.png) |
