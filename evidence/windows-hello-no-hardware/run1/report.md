# e2e windows-hello-no-hardware on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4580 |  |  |
| 2 | setup-start | pass | 601 |  |  |
| 3 | sign-up | pass | 6573 |  |  |
| 4 | windows-hello-no-hardware | fail | 6532 | s9 `wait_until lock-forgot-note --timeout-ms 5000 --screenshot` | wait_until timed out: node `lock-forgot-note` not found [screenshot](04-windows-hello-no-hardware/failure.png) |
