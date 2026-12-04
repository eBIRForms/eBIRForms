# e2e pin-reset-persistence-suite on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5120 |  |  |
| 2 | pin-reset-happy | pass | 4905 |  |  |
| 3 | pin-reset-old-new-proof | pass | 2406 |  |  |
| 4 | pin-reset-persistence | pass | 1 |  |  |
| 5 | pin-reset-mails | pass | 0 |  |  |
