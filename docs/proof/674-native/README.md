driver: gpui-agent-cli 0.5.0

# PR #674 native smoke proof at the c47f05ef kit pin

Invented/demo data only. Every app run used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1`; the iOS run received those as `SIMCTL_CHILD_*`. The database was the runner's scratch file, no database path was named, nothing was sent live, and no Queue/Send/Submit reached a real service.

Commands:

```sh
just e2e macos smoke --allow-send
just e2e ios smoke --allow-send --record
```

Revisions:

| fact | commit / version |
|---|---|
| app commit | `dc979c1b9b7d0f7c9fe038b325d07f993bfa0bd7` |
| app NSH pin (`.github/workflows/nsh.yml`) | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| `nsh --version` | `nsh 0.6.1 (c47f05e)` = `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| sibling `../nsh` checkout | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| kit the app compiled from | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` through the app's `../../nsh` path dependencies |
| window-control plug (`nsh-gpui-agent*` in `nsh/Cargo.lock`) | `0291f9094b99903686046d3c6e3966a6e8c69586` |
| data-plane protocol crate (`gpui-agent` in `nsh/Cargo.lock`) | crates.io `0.5.0` |

## macOS table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 936 |  |  |
| 2 | sign-up | fail | 2619 | s4 `type $tin_field $tin` | occluded_by: new-tp-tin after 2 scroll(s) towards the middle [screenshot](macos/02-sign-up/failure.png) |
| 3 | tax-year | not run | 0 |  | sign-up failed and the suite needs it |
| 4 | navigate | not run | 0 |  | sign-up failed and the suite needs it |
| 5 | open-2551q | not run | 0 |  | sign-up failed and the suite needs it |
| 6 | money-boxes | not run | 0 |  | sign-up failed and the suite needs it |
| 7 | sheet-press | not run | 0 |  | sign-up failed and the suite needs it |
| 8 | delete-row | not run | 0 |  | sign-up failed and the suite needs it |
| 9 | queue | not run | 0 |  | sign-up failed and the suite needs it |
| 10 | birth-date | not run | 0 |  | sign-up failed and the suite needs it |
| 11 | sign-out | not run | 0 |  | sign-up failed and the suite needs it |

## iOS table (iPhone 17 Pro Simulator)

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 2335 |  |  |
| 2 | sign-up | pass | 32151 |  |  |
| 3 | tax-year | pass | 8411 |  |  |
| 4 | navigate | pass | 4136 |  |  |
| 5 | open-2551q | pass | 3518 |  |  |
| 6 | money-boxes | known gap | 2849 | s2 | target_gone: fp-frm2551Qv2018:txt16 (known gap: gap 3: injected paced digits still land as permutations in the money box on iOS even after #403 and even clicking the box first (500.25 read back as .52500 / .52005 / 520.05, gpui-agent-cli 0.4.1); a person's keyed input needs the software keyboard host feature (nsh-gpui-agent#11), which this build does not have) [screenshot](ios/06-money-boxes/failure.png) |
| 7 | sheet-press | skipped | 0 |  | no phone variant |
| 8 | delete-row | setup | 31 |  | $table: no node matches {"id_regex": "^(fp-table-.+)-add$", "group": 1} |
| 9 | queue | fail | 10237 | s5 `click tp-branch-business_start_date` | occluded_by: n537 [screenshot](ios/09-queue/failure.png) |
| 10 | birth-date | known gap | 1443 | s1 | occluded_by: n429 (known gap: gap 1: the date is set in a date sheet) [screenshot](ios/10-birth-date/failure.png) |
| 11 | sign-out | known gap | 1436 | s1 `click nb-avatar` | occluded_by: n429 (known gap: gap 1: a sheet an earlier recipe left open (birth-date's Done press is refused) occludes the account menu; and under BIR_AUTH_BYPASS=1 no lock screen follows Log out (the macOS run of e2e-fixes-apple)) [screenshot](ios/11-sign-out/failure.png) |

## Evidence layout

`macos/report.md`, `macos/report.json`, `macos/run.log`, macOS screenshots and failure trees are under `macos/`. `ios/report.md`, `ios/report.json`, `ios/run.log`, step/failure screenshots and one Simulator recording per executed recipe are under `ios/`. Absolute machine paths in copied text evidence were replaced with `~` or evidence-relative names.

The two failing rows are proof results, not fixes: macOS `sign-up` fails at `s4` with `occluded_by: new-tp-tin after 2 scroll(s) towards the middle`; iOS `queue` fails at `s5` with `occluded_by: n537`. The iOS money-boxes, birth-date and sign-out rows are the runner's named known gaps.

## Main-kit comparison at `04e945f0dc8b094961f8a67d562628ab1a6879cf` / `8c78cfd6`

The same commands were rerun at main `04e945f0dc8b094961f8a67d562628ab1a6879cf` with the tool, sibling checkout and compiled kit all at `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`. Full reports, screenshots, trees and iOS recordings are under `main-8c78cfd6/macos/` and `main-8c78cfd6/ios/`.

| target / recipe / step | c47f05ef kit | main 8c78cfd6 kit | attribution |
|---|---|---|---|
| macOS `sign-up` s4 | fail: `occluded_by: new-tp-tin` | pass | fails only with c47f05ef |
| iPhone `queue` s5 | fail: `occluded_by: n537` | fail: `occluded_by: n537` | already fails on main's kit |
| macOS `queue` | stopped after sign-up | fail at s18: `fp-send-line` not found | different downstream state; not the c47-only sign-up failure |
| iPhone money-boxes / birth-date / sign-out | known gaps | same known gaps | unchanged |

Failure evidence from the c47f05ef run: [macOS screenshot](macos/02-sign-up/failure.png), [macOS element tree](macos/02-sign-up/failure-tree.json), [iPhone screenshot](ios/09-queue/failure.png), [iPhone element tree](ios/09-queue/failure-tree.json).

Occluding nodes in those trees: on macOS `new-tp-tin` is the generic wrapper at x181 y318 w268 h32 covering its child textbox `n11` (`TIN, 9 digits`) at exactly the same bounds; the agent resolved `$tin_field` to `n11`. On iPhone `n537` is a disabled calendar button named `2026-12-02` inside the open business-start-date sheet at x174.67 y711 w52.67 h44; it covers the click point of the underlying `tp-branch-business_start_date` button (`Business start date, not set`, x17 y691 w368 h44).
