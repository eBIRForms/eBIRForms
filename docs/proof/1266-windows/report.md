# e2e a7-copy-state on windows

App 4e8cf29f, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5008 |  |  |
| 2 | finish-setup | pass | 760 |  |  |
| 3 | copy-off | pass | 4281 |  |  |
| 4 | copy-setting-on | pass | 33 |  |  |
| 5 | copy-on | pass | 6183 |  |  |
| 6 | copy-setting-waiting | pass | 12 |  |  |
| 7 | copy-waiting | pass | 5237 |  |  |
| 8 | copy-absent-shared-and-test | pass | 8738 |  |  |

## Verification at this head

Head `4e8cf29f236e7a185f8619e7228da460c32748a4`; the run's `app_commit` is `4e8cf29f`. Host executable `nsh-app-nsh-app-ebirforms-d97e3e8f-windows-host.exe` SHA-256: `608f81779a330847e7735dce39c71e78e2b5a42946ab76bed546197e32ccd7fc`.

| gate | count/result |
|---|---:|
| Windows `a7-copy-state` recipes | 8/8 pass |
| busy-lock close/re-sign-in race regression | 1/1 pass |
| `session::tests` | 162/162 pass |
| account-profile sync tests | 24/24 pass |
| 2551Q typed/lent email tests | 5/5 pass |
| 1601C queue provenance tests | 2/2 pass |
| TIN-move queue regression | 1/1 pass |
| `cargo check -p bir-app-api` | pass |
| `just e2e check a7-copy-state` | pass |
| `cargo fmt --all -- --check` | pass |

The forced regression holds the room write lock through sign-out, starts same-owner re-sign-in while the deferred cleanup is paused after taking the room write, and proves the room connection is not reused for the new session until that cleanup has finished.
