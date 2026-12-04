# e2e pin-reset-cross-account-suite on windows

App b52efc73, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5077 |  |  |
| 2 | pin-reset-cross-account-start | pass | 2050 |  |  |
| 3 | pin-reset-sign-in-b | pass | 5142 |  |  |
| 4 | sign-up-b | pass | 6619 |  |  |
| 5 | pin-reset-cross-account-proof | pass | 2591 |  |  |
