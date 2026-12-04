# e2e windows-524-gate-row2-upgrade-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-no-pin-a | pass | 1988 |  |  |
| 2 | gate524-upgrade | fail | 26016 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](02-gate524-upgrade/failure.png) |
| 3 | legacy-admin-sign-in | not run | 0 |  | gate524-upgrade failed and the suite needs it |
