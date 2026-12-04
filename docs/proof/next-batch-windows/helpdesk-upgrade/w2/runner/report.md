# e2e w2-valid-suite on windows

App 6c7d7012, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 2031 |  |  |
| 2 | w1-first-run-proof | pass | 3147 |  |  |
| 3 | w1-relaunch-to-signin | fail | 610095 | hold-for-manual-probe | wait_until timed out: node `set-pin-page` not found [screenshot](03-w1-relaunch-to-signin/failure.png) |
