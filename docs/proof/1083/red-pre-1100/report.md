# e2e draft-proof-tight on ios

App 97801b3a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9017 |  |  |
| 2 | setup-start | pass | 637 |  |  |
| 3 | sign-up | pass | 22421 |  |  |
| 4 | tax-year | pass | 8338 |  |  |
| 5 | open-2551q | pass | 2743 |  |  |
| 6 | draft-prep | pass | 2449 |  |  |
| 7 | draft-tight | pass | 14607 |  |  |
| 8 | draft-read | fail | 3087 | s8 `assert fp-frm2551Qv2018:txt16 value=1,234.00 --screenshot` | node `fp-frm2551Qv2018:txt16` value: expected "1,234.00", got Some("") [screenshot](08-draft-read/failure.png) |
