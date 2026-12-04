# e2e sweep-clientgate on linux

App c139f3b9, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5827 |  |  |
| 2 | nav | pass | 3816 |  |  |
| 3 | probe | pass | 498 |  |  |
| 4 | finish | pass | 694 |  |  |
| 5 | room | fail | 140 | fill-name | target_gone: new-tp-name [screenshot](05-room/failure.png) |
| 6 | settings | fail | 182 | open-settings | target_gone: menu-account [screenshot](06-settings/failure.png) |
