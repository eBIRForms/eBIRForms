# e2e a7-copy-state on windows

App 275682e1, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 4850 |  |  |
| 2 | finish-setup | pass | 687 |  |  |
| 3 | copy-off | pass | 4372 |  |  |
| 4 | copy-setting-on | pass | 28 |  |  |
| 5 | copy-on | pass | 6104 |  |  |
| 6 | copy-setting-waiting | pass | 15 |  |  |
| 7 | copy-waiting | pass | 5520 |  |  |
| 8 | copy-absent-shared-and-test | pass | 8680 |  |  |

## Verification at this head

Head `275682e1b183bde59d31344b5f640bee8f052d26`; the run's `app_commit` is `275682e1`. Host executable `nsh-app-nsh-app-ebirforms-d97e3e8f-windows-host.exe` SHA-256: `64170fafe9aa445c7378b972bbcf65078da90f0ae615c1318cd27713bceb9011`.

| gate | count/result |
|---|---:|
| Windows `a7-copy-state` recipes | 8/8 pass |
| busy-lock close/re-sign-in race regression | 1/1 pass |
| unfinished-cleanup timeout/different-room regression | 1/1 pass |
| `session::tests` | 163/163 pass |
| account-profile sync tests | 24/24 pass |
| 2551Q typed/lent email tests | 5/5 pass |
| 1601C queue provenance tests | 2/2 pass |
| TIN-move queue regression | 1/1 pass |
| `cargo check -p bir-app-api` | pass |
| `just e2e check a7-copy-state` | pass |
| `cargo fmt --all -- --check` | pass |

The forced race regression holds the room write lock through sign-out, starts same-owner re-sign-in while the deferred cleanup is paused after taking the room write, and proves the room connection is not reused for the new session until that cleanup has finished. The timeout regression keeps that cleanup unfinished, proves a different room open proceeds while the first reuse is waiting, and proves the first reuse fails with a bounded try-again error instead of hanging.
