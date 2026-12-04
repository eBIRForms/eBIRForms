# e2e legacy524-add-twice-suite on macos

App c9c0c60f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4759 |  |  |
| 2 | setup-start | pass | 655 |  |  |
| 3 | sign-up | pass | 8321 |  |  |
| 4 | legacy524-add-twice-case | fail | 25997 | first-offer-after-unlock | wait_until timed out: node `migration-offer` not found [screenshot](04-legacy524-add-twice-case/failure.png) |
