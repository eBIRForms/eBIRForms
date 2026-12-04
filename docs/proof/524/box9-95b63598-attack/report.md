# e2e legacy524-lockhold-suite on macos

App 95b63598, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4716 |  |  |
| 2 | setup-start | pass | 667 |  |  |
| 3 | sign-up | pass | 8200 |  |  |
| 4 | legacy524-lockhold | fail | 7383 | hold-for-external-attacks | connection closed |
