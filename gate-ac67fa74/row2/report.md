# e2e draft-gate-row2-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 2092 |  |  |
| 2 | legacy-unlock-one-pin | pass | 1294 |  |  |
| 3 | draft-gate-row2-tail | fail | 16217 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](03-draft-gate-row2-tail/failure.png) |
