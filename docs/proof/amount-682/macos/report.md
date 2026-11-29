# e2e amount on macos

App ce0dc252, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | amount-open | pass | 313 |  |  |
| 2 | amount-leave | pass | 30362 |  |  |
| 3 | amount-click-end | known gap | 1206 | case3-shown | node `fp-frm2551Qv2018:txt15` value: expected "1,234.57", got Some("51,234.56") (known gap: gpui-agent-cli 0.5.0 cannot preserve a caret clicked at the end: every type/key action first presses the target centre, so the exact click-at-end case is covered by the headless #682 test instead) [screenshot](03-amount-click-end/failure.png) |
