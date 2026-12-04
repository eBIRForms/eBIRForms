# e2e accounts-537-ios-walkthrough on ios

App 5ed1361b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-a | pass | 10110 |  |  |
| 2 | setup-a | pass | 1650 |  |  |
| 3 | taxpayer-a | pass | 23281 |  |  |
| 4 | tax-year-a | pass | 13493 |  |  |
| 5 | profile-prerequisites-a | pass | 1117 |  |  |
| 6 | a-fill-print-queue-2551q | fail | 60812 | s27a | wait_until timed out: node `fp-pill-count` exists but should be absent [screenshot](06-a-fill-print-queue-2551q/failure.png) |
| 7 | sign-out-a | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
| 8 | sign-in-b | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
| 9 | b-zero-profiles-drafts-filings | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
| 10 | sign-out-b | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
| 11 | sign-in-a-return | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
| 12 | a-profile-and-return-intact | not run | 0 |  | a-fill-print-queue-2551q failed and the suite needs it |
