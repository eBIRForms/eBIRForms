# eBIRForms app dry run on upstream NSH 0.8.0

Branch: `kit/nsh-080-dry-run`. Current kit pin: `hexuria/nsh` `line/0.8.0` at `f931a916f2cdc414c1e9ec09ab849fb35b6e1975`; CLI `nsh 0.8.0+hexuria.1 (f931a91)`. The first dry-run compile/test numbers below were taken at the earlier 0.8 commit `fc94695ccd0ef18cb93ed7e6b89d59ea9bc9ee1f` without the agent feature; the pin moved to `f931a916` because plug `6472b1b9` requires its snapshot API.

Safety: every app/test run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; no production sign-in, production relay, real BIR, or `BIR_SFTP_LIVE` was used. The macOS run used a scratch database and no Queue/Send/Submit.

## Device comparison at the final pin

macOS smoke through gpui-agent, `--accounts mock --allow-send`, gpui-agent-cli 0.5.0. Old baseline: `cabebb93` plus the accounts batch content on the pinned kit (`88cc9f247`, plug `365adda2`). New: this branch at the final pin (`f931a916`, plug `6472b1b9`). Separate target directories.

| recipe | pinned kit | NSH 0.8 |
|---|---|---|
| sign-in-mock-fresh | pass | pass |
| setup-start | pass | pass |
| sign-up | pass | pass |
| tax-year | pass | pass |
| navigate | pass | pass |
| open-2551q | pass | pass |
| money-boxes | pass | pass |
| sheet-press | skipped: no desktop variant | skipped: no desktop variant |
| delete-row | pass | pass |
| queue-send | pass | pass |
| queue | pass | pass |
| birth-date | pass | pass |
| sign-out | pass | pass |

`sign-out` was rerun twice by itself after merging the accounts batch: pass in 2710 ms and 2804 ms. The full smoke then passed end to end; its `sign-out` pass was 2832 ms.

Cold build + first window ready: pinned kit 103.510 s; NSH 0.8 205.947 s. Smoke recipe wall time was 131.165 s old versus 143.870 s new.

## Counts at the first dry-run kit (`fc94695`)

| gate | before adaptations | after adaptations |
|---|---:|---:|
| `just nsh-check` | failed: 4 TypeScript errors | passes after the module pin: 0 TypeScript errors |
| nsh host crate tests inside `just nsh-test` | 181 run, 179 passed, 0 failed, 2 ignored | 181 run, 179 passed, 0 failed, 2 ignored |
| TypeScript/headless files | 245 files, 229 passed, 16 failed | 245 files, 245 passed, 0 failed |
| TypeScript/headless tests | 2444 run, 2398 passed, 45 failed, 1 skipped | 2444 run, 2443 passed, 0 failed, 1 skipped |

The before log is `<job-log>/nsh080-test-before5.log`; the final after log is `<job-log>/nsh080-final2-logs/full.log` on the machine that ran the dry run.

## Compile failures

| file:line | first error | class | result |
|---|---|---|---|
| `nsh/ui/fields.tsx:507` and `:929` | wrapper object is missing `InputRef.clearSelection` and `InputRef.selectAll` | upstream API change: `ViewRef` gained these methods in upstream `c60e6d8af` (`text: Add ViewRef.selectAll()...`) | fixed in `bbd5bfb` by forwarding both methods |
| `nsh/shell/chrome.ts:26` | `Property 'inGlobalMenu' does not exist on type 'MenuModule'` | old-fork API absent upstream | fixed by carrying `nsh-global-menu` in this repository as `nsh/modules/global-menu` and following `GlobalMenu.onChange` |
| `nsh/shell/desktop/actions.ts:48` | `Property 'available' does not exist on type 'TrayModule'` | old-fork API absent upstream | fixed by the in-repository module; macOS/Windows keep their always-available tray rule and Linux asks the module |

## `nsh-global-menu` wiring result

The module now wires in the upstream shape from a public path inside this repository:

```json
"dependencies": {
  "nsh-global-menu": {
    "path": "modules/global-menu",
    "targets": ["linux"]
  }
}
```

The module source imported at `dfbb6620bc64504b84f3a1173b393e38f30720da` gives the crate an inert `#[native_module("nsh-global-menu")]` root off Linux, so the all-target describe build is clean. It depends on the published `nsh-*` 0.8.0 crates instead of a second Git copy; the app's generated workspace patches those crates to the one kit checkout. Direct cargo builds carry the same `[patch.crates-io]` table for the same reason. With that, `just nsh-check` passes with 0 TypeScript errors and builds `nsh-app-ebirforms, nsh-global-menu`.

The desktop tests use `OpenOptions.modules` stand-ins only where a Linux test describes a panel with a StatusNotifier host (or explicitly no tray). This preserves the user-facing assertions: macOS/Windows still always offer tray hide; ordinary Linux does only while the module says a host exists; GNOME without one gets Quit/Cancel. One adjacent upstream focus change surfaced there: the no-tray dialog no longer had Quit on the keyboard, so the app now focuses that default destructive choice explicitly rather than weakening the Enter test.

## Adaptations committed on this branch

| commit | reason |
|---|---|
| `42d1d098` | point the dry-run pin at `line/0.8.0` `fc94695` |
| `bbd5bfb` | forward `clearSelection()` and `selectAll()` in the app's custom `InputRef` wrapper objects; upstream `ViewRef` now requires them |
| `35ff29c` | treat the startup TIN read as fresh when upstream 0.8 reports initial window focus; fixes the duplicate startup account reads |
| `4ed8d6b` | update the PIN test: headless upstream now carries platform select-all, so Mod+A really selects the code |
| `76d0e37` | type directly in the row amount input; upstream no longer treats a plain input itself as a pressable ancestor in the test driver |
| `fc5a6ac` | keep `hideOthers`/`showAll` roles in the locked macOS app menu, which upstream `f49b2724f` requires before it recognizes the app menu as complete |
| `35112460` | red→green keep fast TIN bursts in order by applying the caret-ahead guard upstream added in `4ec4ee2b` |
| `6393bf7c` | red→green wire the Linux global-menu module and move the app off removed `Menu.inGlobalMenu`/`Tray.available` APIs |
| `ce2134b5` | red→green restore sign-in focus/selection, owner-flip behavior and compact-width measurement under upstream 0.8 focus/layout behavior |
| `74379ae2` | red→green cap narrow forms by the real window width so late implicit-window resizes cannot leave wide controls mounted off-screen |
| `4d1df054` | red→green resize tall shot windows after mount because the upstream hidden host can consume the launch-time viewport first |

## Failure table

“Fixed” means the same focused file passed after the adaptation. “Open” means no honest app-side adaptation was found in the dry run.

| failure | first error / evidence | class | result |
|---|---|---|---|
| `screens/taxpayer/tinsRefresh.test.tsx:32` — at start the account is asked once; after Activate; opening Fix (3 tests) | expected 1 `account_tins(0)` read, got 2 | upstream behavior change: initial window focus is now reported where the old line did not report it | fixed by `35ff29c` |
| `screens/taxpayer/tins.test.tsx:48` — fix row opens the account link | expected 1 read, got 2 | same initial-focus behavior | fixed by `35ff29c` |
| `ui/pincells.test.tsx:102` — phone and desktop Mod+A cases (2 tests) | expected `"12349"`, got `"9"` | test written for old headless behavior; upstream standard menus/headless keyboard now perform select-all | fixed in the test by `4ed8d6b` |
| `screens/form/FormPageRowDelete.test.tsx` — phone row amount | no pressable view matches `id:fp-txtATCAmt2` | test pressed a plain input unnecessarily; upstream press resolution does not treat the input itself as a pressable ancestor | fixed in the test by `76d0e37` |
| `shell/desktop/desktop.test.tsx` — 13 tests with `Error: not a function` at `shell/desktop/actions.ts:48` or `shell/chrome.ts:26` | `Tray.available()` / `Menu.inGlobalMenu()` absent | old-fork API absent upstream | fixed by the module pin and call-site move; focused file is 22/22 green |
| `shell/desktop/hotkeyRecorder.test.tsx` — recorder test | same `trayShows` failure at `shell/desktop/actions.ts:48` | old-fork API absent upstream | fixed by the module pin and call-site move |
| `shell/desktop/keysRecorder.test.tsx` — 3 tests | same `trayShows`/`Menu.inGlobalMenu` failure | old-fork API absent upstream | fixed by the module pin, call-site move and Linux module fake; focused file is 4/4 green |
| `shell/menuRow.test.tsx` — 3 tests | `Menu.inGlobalMenu` failure at `shell/chrome.ts:26` | old-fork API absent upstream | fixed by the module pin and call-site move |
| `shell/narrow.test.tsx` — narrow Windows/Linux menu | `Menu.inGlobalMenu` failure at `shell/chrome.ts:26` | old-fork API absent upstream | fixed by the module pin and call-site move |
| `shots/desktop.test.tsx` — 3 tests | `Tray.available` failure at `shell/desktop/actions.ts:48` | old-fork API absent upstream | fixed by the module pin and call-site move |
| `shell/desktop/desktop.test.tsx` — macOS Cmd+Q locked case | `mod+h had no effect in 15000 ms` | upstream standard application-menu completion (`f49b2724f`) added a parallel standard app menu because the locked menu lacked `hideOthers`/`showAll` | fixed by `fc5a6ac` and the module pin; the headless desktop file is green |
| `screens/auth/gate.test.tsx:531` — phone and desktop Change-email selection (2 tests) | expected `"x"`, got `"juana@example.comx"` | upstream input selection behavior: `ae5bf454` reports macOS selection before text and `d4518d806` drops stale selection sets; upstream headless also lacks the old fork's arbitrary-caret model (`5b2f70552` was ours) | fixed app-side: the one-shot programmatic Change-email focus uses the input's real `selectTextOnFocus`; later taps keep normal caret behavior |
| `screens/auth/gate.test.tsx` — after Resend, six digits typed with no tap | `id:frame` never showed in 15 s | upstream `178db2473` ends a field's editing when the user presses outside it; on desktop the Resend press therefore takes the boxes' focus | fixed app-side: normal Resend now uses the same guarded refocus already used after too many tries |
| `screens/taxpayer/tins.test.tsx` — owner change clears old chips | `id:tp-tin-status-state` never showed in 5 s after the owner flip | upstream 0.8 reports initial window focus where the old line did not (the same lifecycle change behind the fixed duplicate startup reads) | test adapted without weakening it: the fake owner flips after the extra cached startup-focus read, so the panel read is still owner B failing and must clear A's chips |
| `screens/home/home.test.tsx:72` — desktop width 700 compact rows | expected no wide TIN line, got it | upstream `9b92b2d8` moves layout to Taffy 0.16; the measured `w-full` column can report its max-width cap rather than the available width | fixed app-side: measured width is capped by the shell's own content-column calculation |
| `shots/ffbugs.test.tsx` — 3 narrow date-shot tests; `shots/ffdates.test.tsx` — 2; `shots/ffperiods.test.tsx` — 2 | no pressable view matches the narrow date field (`id:fp-...#date` or range end) | upstream `bbce8e1af` moves desktop runs to a hidden host/implicit first window, so a requested 420-point viewport can arrive after the first 1440-point layout; the overflowing wide form then kept itself wide and the narrow touch button was never in view | fixed app-side: the form's breakpoint and outer width are capped by the real window width, so the touch date button is the 362×44 pressable control a user sees |
| `shots/ffrowline.test.tsx` — Check anchor | `text:/needs? attention/` did not go away in 15 s | the same upstream `bbce8e1af` hidden-host width change wrongly kept the wide navigator mounted at 420 points; its persistent `parts need attention` line made the toast wait impossible | fixed by the same form-width correction; the test and its user-visible assertion are unchanged |
| `shots/ffgated.test.tsx` — the two tall 420-point part-height shots | `id:fp-section-2` never showed; the pill did open (`All sections, shown`) but the sheet was laid out nowhere because the launch-time 420×2000 resize never reached the implicit window | the same upstream `bbce8e1af` hidden-host/implicit-window change: `open`'s requested desktop viewport can be consumed before the window exists, while a post-mount `setViewport` reaches it | test adapted only to enforce its intended viewport after mount (`setViewport`); every section, row and height assertion is unchanged |

## macOS real-window run

Run once at `76d0e3798efcdedffc331a941fd0e281ca43f5d8` with a scratch database; the short visual verification of the menu fix ran at `fc5a6acaaab4267c6f397ae19a35bb54692970a2` (the report itself is uncommitted at that point). Evidence media is on branch `proof-media/946` under [`docs/proof/nsh-080/app-run/`](https://github.com/eBIRForms/eBIRForms/blob/proof-media/946/docs/proof/nsh-080/app-run/).

Visible results:

- Before adaptation, the locked/sign-in surface showed two adjacent eBIRForms menus. Cause: upstream `f49b2724f` now completes application menus with the platform standard menu unless the first menu has the standard app-menu roles. Fixed by `fc5a6ac`; the rerun showed one menu with About, Hide eBIRForms, Hide Others, Show All and Quit.
- Unlocked menus looked correct: eBIRForms, File, Edit, View, Window, Help, Profiles.
- Fast typing TIN `000123453` in the digit cells reordered digits (`001234530` in the pre-fix proof run; an earlier probe also produced `530001200`). Cause isolated to upstream `4ec4ee2b629dc2e50a2b4cc8667b7f63d8690a43` selection-before-text ordering; the app had copied the pre-fix OTP caret rule. Fixed app-side in `nsh/ui/fields.tsx`; proof and the driver-fidelity limit are in `docs/proof/nsh-080/tin-burst.md` with before/after GIFs.
- Print preview opened correctly as a separate `BIR Form 2551Q` window and rendered the two-page demo sheet. The Window menu listed the main and preview windows and refocused the preview correctly.
- The real Lock app action returned to the sign-in page, as the app's own tests expect. The debug owner-lock page rendered PIN/account/Face ID UI; the preview was closed by then.

## Building this branch on Windows

The app branch is `kit/nsh-080-dry-run`. The kit is `hexuria/nsh` `line/0.8.0` at exactly `f931a916f2cdc414c1e9ec09ab849fb35b6e1975`. Build the CLI without the agent feature (its default features):

```powershell
git clone https://github.com/hexuria/nsh.git C:\w\nsh
Set-Location C:\w\nsh
git checkout f931a916f2cdc414c1e9ec09ab849fb35b6e1975
$env:RUSTUP_TOOLCHAIN = "1.99.0"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:RUST_MIN_STACK = "268435456"
cargo install --locked --path crates/nsh-cli --root "$HOME\BuwizNsh\tools"

git clone https://github.com/eBIRForms/eBIRForms.git C:\w\ebirforms
Set-Location C:\w\ebirforms
git checkout kit/nsh-080-dry-run
$env:Path = "$HOME\BuwizNsh\tools\bin;C:\Strawberry\perl\bin;C:\Strawberry\perl\site\bin;C:\Strawberry\c\bin;C:\Program Files\NASM;$env:Path"
$env:BUWIZ_NO_KEYCHAIN = "1"; $env:EBIR_TEST_ENV = "1"; $env:BIR_AUTH_BYPASS = "1"; $env:BIR_SFTP_DRY_RUN = "1"
Remove-Item Env:BIR_SFTP_LIVE -ErrorAction SilentlyContinue
just nsh-check
Set-Location .\nsh
nsh build
```

The prerequisites are the repository's Windows prerequisites: MSVC Build Tools with the C++ workload and Windows SDK, LLVM/libclang, Strawberry Perl, NASM, WebView2, PowerShell 7, Rust 1.99.0 and `just`. Use a scratch database for any real run and never set `BIR_SFTP_LIVE`.

## Upstream follow-ups found today

1. Decide the correct adaptation for upstream input selection/focus ordering in the sign-in email field and code cells. The fast-TIN reordering itself is fixed app-side; the remaining driver gap is that the kit macOS synthetic typing path cannot reproduce real keyboard ordering (issue text in `docs/proof/nsh-080/tin-burst.md`).
2. Route the two upstream driver gaps if desired: synthetic typing cannot reproduce real keyboard ordering (`docs/proof/nsh-080/tin-burst.md`), and the hidden desktop host can consume a launch-time viewport before the implicit window exists (failure table). No app-side test failure remains.
