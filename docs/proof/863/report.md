# e2e restore-hold on linux

App 8fce8219, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5801 |  |  |
| 2 | restore-hold-setup | pass | 251 |  |  |
| 3 | restore-hold-plain | pass | 413 |  |  |
| 4 | restore-hold-before | pass | 57 |  |  |
| 5 | restore-hold-held | pass | 190 |  |  |
| 6 | restore-hold-after | pass | 216 |  |  |
| 7 | restore-hold-claimed | pass | 132 |  |  |
| 8 | restore-hold-claimed-state | pass | 291 |  |  |
| 9 | restore-hold-claimed-resolve | pass | 1298 |  |  |
