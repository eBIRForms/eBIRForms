# e2e review-account-refusal on macos

App 7b426ced, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-review-account | fail | 21587 | s5 `wait_until gate-code-boxes --timeout-ms 20000` | wait_until timed out: node `gate-code-boxes` not found [screenshot](01-sign-in-review-account/failure.png) |
| 2 | review-account-refusal | not run | 0 |  | sign-in-review-account failed and the suite needs it |
