# e2e pin-reset-live-code-suite on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5356 |  |  |
| 2 | pin-reset-close-again | fail | 19059 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](02-pin-reset-close-again/failure.png) |
