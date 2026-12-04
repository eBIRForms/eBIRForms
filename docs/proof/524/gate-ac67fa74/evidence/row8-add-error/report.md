# e2e windows-524-row8-add-error-suite on windows

App ac67fa74, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh-pin | pass | 4711 |  |  |
| 2 | setup-start | pass | 745 |  |  |
| 3 | sign-up | pass | 7324 |  |  |
| 4 | gate524-row8-add-error | fail | 15777 | capture-add-error-tree | node `proof-end-never` not found [screenshot](04-gate524-row8-add-error/failure.png) |
