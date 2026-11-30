# Issue #765 ZIP-picker evidence

Invented/demo data only. Every run used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1` (on iOS also as `SIMCTL_CHILD_*`), a runner-owned scratch database that the runner removed, dry-run mode only, and no production relay or live BIR.

Commands:

```sh
just e2e ios smoke --allow-send --only setup-start --only sign-up --record --out <out>
just e2e macos smoke --allow-send --only setup-start --only sign-up --record --out <out>
python3 -m scripts.e2e check smoke
```

## Result

There is **no first bad NSH kit commit** in `8c78cfd6..c47f05ef` for this failure. The supposed good endpoint is red with the same unmodified phone recipe:

| app | NSH kit | recipe | setup-start | sign-up |
|---|---|---|---|---|
| `2258d13f` | `8c78cfd6` | original | pass, 1,672 ms | fail at s10, 19,241 ms |
| `e7b3b7ac` | `8c78cfd6` | original | pass, 1,677 ms | fail at s10, 17,584 ms |
| `2258d13f` | `ea6157ce` (parent of `9825a9e3`) | original | pass, 1,704 ms | fail at s10, 19,334 ms |
| `2258d13f` | `c47f05ef` | original | pass, 1,794 ms | fail at s10, 19,288 ms |
| `ddb7e5de` | `c47f05ef` | fixed | pass, 1,652 ms | **pass, 24,276 ms** |

The original failure is `wait_until timed out: node new-tp-zip_code-opt-1000 not found` at s10.

macOS at the fixed app commit and `c47f05ef` remains green:

| target | app | NSH kit | setup-start | sign-up |
|---|---|---|---|---|
| macOS | `ddb7e5de` | `c47f05ef` | pass, 724 ms | **pass, 7,612 ms** |

`python3 -m scripts.e2e check smoke`: 11 recipes, 0 problems.

## Cause

This was not a Taffy 0.16 sheet-layout regression and not an app sheet sizing bug.

The phone recipe fills the address with `set_value`; that leaves the iOS software keyboard open. At the moment of the original ZIP-trigger click, the keyboard covers the part of the window containing the trigger: [s9-keyboard-covers-zip.png](iphone-before-c47/02-sign-up/s9-keyboard-covers-zip.png). gpui-agent presses native window coordinates. The software keyboard is outside the app's semantic tree, so the driver's in-tree occlusion detection cannot know that the trigger is covered; the press does not open the sheet. The later timeout screenshot can show the keyboard already dismissed, so [s10-no-sheet.png](iphone-before-c47/02-sign-up/s10-no-sheet.png) is the end state, not the moment of the press.

The zero height in [failure-tree.json](iphone-before-c47/02-sign-up/failure-tree.json) is also not a laid-out-open sheet measuring zero. Both closed inline placeholders measure height zero there: `new-tp-zip_code-sheet` is x33 y612 w336 h0, and the never-opened `new-tp-rdo_code-sheet` is likewise x33 y696 w336 h0.

With the form first scrolled so the trigger is reachable, the same app/kit combination opens the ZIP sheet and renders rows: [s10-sheet-open.png](iphone-after-c47/02-sign-up/s10-sheet-open.png). The full sign-up then reaches the forms page: [final-forms.png](iphone-after-c47/02-sign-up/final-forms.png).

## Fix

`ddb7e5dec267ff313be6ca6cab6ac440e5925934` changes only `agent-recipes/e2e/sign-up-phone.json`:

1. scroll `auth-scroll` by 300 px and wait for the ZIP trigger before pressing it;
2. scroll `auth-scroll` by 300 px and wait for Create taxpayer before pressing it.

No product code, Rust crate, or NSH kit code changed. The copied after-receipt is historical evidence for the first version of this recipe change; the main-branch recipe uses those targeted `wait_until` steps rather than untargeted 400 ms waits.

## Files

- Before at `2258d13f` / `c47f05ef`: [report](iphone-before-c47/report.md), [failure tree](iphone-before-c47/02-sign-up/failure-tree.json), [recording](iphone-before-c47/02-sign-up/recording.mp4)
- Control at `2258d13f` / `8c78cfd6`: [report](iphone-control-base-8c78cfd6/report.md), [failure tree](iphone-control-base-8c78cfd6/02-sign-up/failure-tree.json)
- After on iPhone at `ddb7e5de` / `c47f05ef`: [report](iphone-after-c47/report.md), [receipt](iphone-after-c47/02-sign-up/receipt.json), [recording](iphone-after-c47/02-sign-up/recording.mp4)
- After on macOS at `ddb7e5de` / `c47f05ef`: [report](macos-after-c47/report.md), [receipt](macos-after-c47/02-sign-up/receipt.json), [final screenshot](macos-after-c47/02-sign-up/final.png)

Absolute machine paths in copied JSON evidence were replaced with `~`.
