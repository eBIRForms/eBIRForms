# e2e row2-held-file on windows

App 877d5f5c, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 2011 |  |  |
| 2 | held-move-first | pass | 1360 |  |  |
| 3 | held-move-second | fail | 19793 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](03-held-move-second/failure.png) |
| 4 | held-room-sign-in | not run | 0 |  | held-move-second failed and the suite needs it |
| 5 | held-room-proof | not run | 0 |  | held-move-second failed and the suite needs it |
