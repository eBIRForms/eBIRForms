# e2e sweep-clientgate4 on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5269 |  |  |
| 2 | nav | pass | 4837 |  |  |
| 3 | probe | pass | 480 |  |  |
| 4 | finish | pass | 652 |  |  |
| 5 | save | fail | 16604 | saved | wait_until timed out: node `tp-tabs-profile` not found [screenshot](05-save/failure.png) |
| 6 | sec2 | fail | 211 | avatar | `node 1372` is not pressable [screenshot](06-sec2/failure.png) |
