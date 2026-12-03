# e2e 1043-owner-return on macos

App 6169a30e, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 4845 |  |  |
| 2 | lock-for-client | pass | 1433 |  |  |
| 3 | client-sign-in | pass | 1299 |  |  |
| 4 | client-locks | pass | 1093 |  |  |
| 5 | owner-returns | pass | 1013 |  |  |
