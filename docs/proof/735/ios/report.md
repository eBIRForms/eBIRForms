# e2e smoke on ios

App 703894e2, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1859 |  |  |
| 2 | sign-up | pass | 25898 |  |  |
| 3 | tax-year | pass | 13372 |  |  |
| 4 | navigate | pass | 3435 |  |  |
| 5 | open-2551q | pass | 3830 |  |  |
| 6 | money-boxes | pass | 18731 |  | fallback: needs a host listing system.keyboard_hide; filed as #806 |
| 7 | sheet-press | skipped | 0 |  | no phone variant; filed as #807 |
| 8 | delete-row | known gap | 12456 | s10 | `node 8170` is disabled (known gap: #802: Delete row stays disabled while the row amount edit is focused) [screenshot](08-delete-row/failure.png) |
| 9 | queue-send | fail | 1419 | s0a | occluded_by: n395 — cascade from #802: the delete-row sheet stayed open over the app [screenshot](09-queue-send/failure.png) |
| 10 | queue | fail | 1419 | s0a | occluded_by: n395 — cascade from #802: the delete-row sheet stayed open over the app [screenshot](10-queue/failure.png) |
| 11 | birth-date | fail | 1391 | s1 | occluded_by: n395 — cascade from #802: the delete-row sheet stayed open over the app [screenshot](11-birth-date/failure.png) |
| 12 | sign-out | fail | 1402 | s1 `click nb-avatar` | occluded_by: n395 — blocked by #802: the click was refused at the avatar, before Log out, so the #450 lock-screen gap never applied [screenshot](12-sign-out/failure.png) |
