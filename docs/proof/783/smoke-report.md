# e2e smoke on ios

App code unchanged from 2cae3dbf (the branch adds recipes, a test and docs only; the run was at the branch head), gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1669 |  |  |
| 2 | sign-up | pass | 23798 |  |  |
| 3 | tax-year | pass | 13306 |  |  |
| 4 | navigate | pass | 3364 |  |  |
| 5 | open-2551q | pass | 3953 |  |  |
| 6 | money-boxes | pass | 19026 |  | fallback: needs a host listing system.keyboard_hide |
| 7 | sheet-press | skipped | 0 |  | no phone variant |
| 8 | delete-row | known gap | 12570 | s10 | `node 8182` is disabled (known gap: gap 1: the row drawer is a sheet on a phone) [screenshot](08-delete-row/failure.png) |
| 9 | queue-send | needs | 0 |  | needs a host listing system.keyboard_hide |
| 10 | queue | needs | 0 |  | needs a host listing system.keyboard_hide |
| 11 | birth-date | fail | 1432 | s1 | occluded_by: n399 [screenshot](11-birth-date/failure.png) |
| 12 | sign-out | known gap | 1439 | s1 `click nb-avatar` | occluded_by: n399 (known gap: issue #450: BIR_AUTH_BYPASS=1 leaves no lock screen after Log out) [screenshot](12-sign-out/failure.png) |
