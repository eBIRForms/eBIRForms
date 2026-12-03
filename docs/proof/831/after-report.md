# e2e smoke on windows

App 377f75cf, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | fail | 21933 | s7 `wait_until setup-solo --timeout-ms 20000` | wait_until timed out: node `setup-solo` not found [screenshot](01-sign-in-mock-fresh/failure.png) |
