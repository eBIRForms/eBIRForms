# e2e windows-524-row6-close-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh-pin | pass | 4692 |  |  |
| 2 | setup-start | pass | 755 |  |  |
| 3 | gate524-row6-close | fail | 40644 |  | the relaunched app did not prove the same scratch device after the recipe: the info answer is missing device_dir, rooms_mode and database_path [screenshot](03-gate524-row6-close/failure.png) |
