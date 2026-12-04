# e2e draft-gate-row9b-suite on macos

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4862 |  |  |
| 2 | setup-start | pass | 624 |  |  |
| 3 | sign-up | pass | 8001 |  |  |
| 4 | draft-gate-row9b-steps | fail | 21164 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](04-draft-gate-row9b-steps/failure.png) |
