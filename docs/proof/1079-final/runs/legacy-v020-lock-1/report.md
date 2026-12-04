# e2e legacy-v020-lock on windows

App 96ef01ee, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-legacy-mock | pass | 1960 |  |  |
| 2 | legacy-v020-unlock | pass | 1317 |  |  |
| 3 | legacy-v020-relaunch-admin | pass | 10986 |  |  |
