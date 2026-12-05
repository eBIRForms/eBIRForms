# e2e profile-import-undo-mock on macos

App f28b7ce0, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10885 |  |  |
| 2 | setup-helpdesk | pass | 6251 |  |  |
| 3 | import-profile-seam | pass | 9614 |  |  |
| 4 | undo-import-seam | pass | 7837 |  |  |
