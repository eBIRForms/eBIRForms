# e2e store-shots-ios on ios

App 5ed1361b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | store-00-sign-in-shot | pass | 199 |  |  |
| 2 | store-01-signin | pass | 10844 |  |  |
| 3 | store-02-setup | pass | 468 |  |  |
| 4 | store-03-sign-up | pass | 23397 |  |  |
| 5 | store-04-tax-year | pass | 6969 |  |  |
| 6 | store-06-library-form | fail | 12063 | s5 | wait_until timed out: node `new-return-2551Q` not found [screenshot](06-store-06-library-form/failure.png) |
| 7 | store-07-fill-form | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 8 | store-08-totals | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 9 | store-09-print | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 10 | store-09-print-close | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 11 | store-05-home | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 12 | store-10-profile | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 13 | store-11-settings | not run | 0 |  | store-06-library-form failed and the suite needs it |
| 14 | store-12-home-landscape | not run | 0 |  | store-06-library-form failed and the suite needs it |
