# e2e 1079-move-background-suite on ios

App 3b291a9a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 6413 |  |  |
| 2 | 1079-move-background | fail | 43615 |  | no reply from 127.0.0.1:17421 within 8000 ms: the host is up but did not answer (busy or animating); raise the timeout |
