# e2e nsh531-close-proof on windows

App 26455b3b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4736 |  |  |
| 2 | setup-start | pass | 592 |  |  |
| 3 | sign-up | pass | 6420 |  |  |
| 4 | tax-year | pass | 3572 |  |  |
| 5 | profile-facts | pass | 87 |  |  |
| 6 | open-2551q | pass | 2705 |  |  |
| 7 | prep-amount | pass | 1001 |  |  |
| 8 | close-x-1 | pass | 15596 |  |  |
| 9 | close-x-2 | pass | 19460 |  |  |
| 10 | close-x-3 | pass | 22892 |  |  |
| 11 | close-alt-1 | pass | 15598 |  |  |
| 12 | close-alt-2 | pass | 16009 |  |  |
| 13 | close-alt-3 | pass | 18095 |  |  |
| 14 | minimize-busy | pass | 7442 |  |  |
| 15 | minimize-proof | pass | 368 |  |  |
