# e2e pin-reset-expired-suite on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5114 |  |  |
| 2 | pin-reset-expired-before | pass | 1540 |  |  |
| 3 | wait-pin-reset-expiry | pass | 610001 |  |  |
| 4 | pin-reset-expired-after | pass | 4244 |  |  |
