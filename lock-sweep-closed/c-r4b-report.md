# e2e sweep-run-c-r4 on linux

App 2c88f160, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in | pass | 5335 |  |  |
| 2 | plant | pass | 159 |  |  |
| 3 | plant-client | pass | 169 |  |  |
| 4 | enable | pass | 3811 |  |  |
| 5 | r4probe | pass | 3223 |  |  |
| 6 | client-submit | pass | 1422 |  |  |
| 7 | scope | pass | 936 |  |  |
| 8 | r4return | pass | 1865 |  |  |
