# e2e pin-reset-nextbatch-suite on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5145 |  |  |
| 2 | lock-forgot-mock | pass | 4846 |  |  |
| 3 | pin-reset-old-new-proof | pass | 2443 |  |  |
