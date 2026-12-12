# e2e a4-two-accounts on macos

App 4b32bdd2, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 4892 |  |  |
| 2 | setup-a | pass | 580 |  |  |
| 3 | taxpayer-one | pass | 8028 |  |  |
| 4 | tax-year-one | pass | 5965 |  |  |
| 5 | facts-one | pass | 80 |  |  |
| 6 | ask-one | pass | 1967 |  |  |
| 7 | seed-two | pass | 110 |  |  |
| 8 | tax-year-two | pass | 5363 |  |  |
| 9 | facts-two | pass | 92 |  |  |
| 10 | ask-two | pass | 2073 |  |  |
| 11 | sign-out-a | pass | 2839 |  |  |
| 12 | sign-in-b | pass | 4503 |  |  |
| 13 | setup-b | pass | 650 |  |  |
| 14 | allow-view-one | pass | 953 |  |  |
| 15 | sign-out-b | pass | 2756 |  |  |
| 16 | return-a | pass | 3643 |  |  |
| 17 | select-one | pass | 86 |  |  |
| 18 | view-blocks | pass | 4251 |  |  |
| 19 | sign-out-a-again | pass | 2711 |  |  |
| 20 | return-b | pass | 3957 |  |  |
| 21 | allow-file-two | pass | 1529 |  |  |
| 22 | sign-out-b-again | pass | 2855 |  |  |
| 23 | return-a-again | pass | 3795 |  |  |
| 24 | select-two | pass | 54 |  |  |
| 25 | open-second-return | pass | 2675 |  |  |
| 26 | full-goes | pass | 15405 |  |  |
