# e2e restore-hold on linux

App 7b426ced, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5775 |  |  |
| 2 | restore-hold-setup | pass | 254 |  |  |
| 3 | restore-hold-plain | pass | 437 |  |  |
| 4 | restore-hold-before | pass | 95 |  |  |
| 5 | restore-hold-held | pass | 198 |  |  |
| 6 | restore-hold-after | pass | 246 |  |  |
