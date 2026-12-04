# e2e owner-return-handoff on macos

App eab4fd8f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4705 |  |  |
| 2 | setup-start | pass | 627 |  |  |
| 3 | sign-up | pass | 8440 |  |  |
| 4 | client-second-profile | pass | 170 |  |  |
| 5 | enable-client-handoff | pass | 4748 |  |  |
| 6 | client-sign-in-open | pass | 1866 |  |  |
| 7 | client-sign-in-submit | pass | 1260 |  |  |
| 8 | client-scope-proof | pass | 1531 |  |  |
| 9 | owner-return-first-pin | pass | 2977 |  |  |
