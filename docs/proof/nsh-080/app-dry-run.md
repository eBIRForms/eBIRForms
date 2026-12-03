# eBIRForms app dry run on upstream NSH 0.8.0

Throwaway branch: `kit/nsh-080-dry-run`. Kit: `hexuria/nsh` `line/0.8.0` at `fc94695ccd0ef18cb93ed7e6b89d59ea9bc9ee1f`; CLI `nsh 0.8.0+hexuria.1 (fc94695)`, built without the agent feature. App pin commit: `42d1d098a`.

Safety: every app/test run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; no production sign-in, production relay, real BIR, or `BIR_SFTP_LIVE` was used. The macOS run used a scratch database and no Queue/Send/Submit.

## Counts

| gate | before adaptations | after adaptations |
|---|---:|---:|
| `just nsh-check` | failed: 4 TypeScript errors | failed: 2 TypeScript errors (`Menu.inGlobalMenu`, `Tray.available`) |
| nsh host crate tests inside `just nsh-test` | 181 run, 179 passed, 0 failed, 2 ignored | 181 run, 179 passed, 0 failed, 2 ignored |
| TypeScript/headless files | 245 files, 229 passed, 16 failed | 245 files, 232 passed, 13 failed |
| TypeScript/headless tests | 2444 run, 2398 passed, 45 failed, 1 skipped | 2444 run, 2405 passed, 38 failed, 1 skipped |

The before log is `/Users/devin/job-618/nsh080-test-before5.log`; the after log is `/Users/devin/job-618/nsh080-test-after.log` on the machine that ran the dry run.

## Compile failures

| file:line | first error | class | result |
|---|---|---|---|
| `nsh/ui/fields.tsx:507` and `:929` | wrapper object is missing `InputRef.clearSelection` and `InputRef.selectAll` | upstream API change: `ViewRef` gained these methods in upstream `c60e6d8af` (`text: Add ViewRef.selectAll()...`) | fixed in `bbd5bfb` by forwarding both methods |
| `nsh/shell/chrome.ts:26` | `Property 'inGlobalMenu' does not exist on type 'MenuModule'` | old-fork API absent upstream | open; replacement module wiring does not work yet (below) |
| `nsh/shell/desktop/actions.ts:48` | `Property 'available' does not exist on type 'TrayModule'` | old-fork API absent upstream | open; replacement module wiring does not work yet (below) |

## `nsh-global-menu` wiring probe

Wiring was tried exactly in the upstream shape:

```json
"dependencies": {
  "nsh-global-menu": {
    "github": "hexuria/nsh-global-menu",
    "rev": "70e816a6ded66e79126ff6a1548068a92748dcf4",
    "targets": ["linux"]
  }
}
```

`nsh add` resolved the private repository and wrote `nsh.lock`; **the wire does not work today**. `just nsh-check` then failed in the generated `describe` crate: `a crate of the app ... has no #[native_module("…")] at its root` for `nsh-global-menu`. The module's whole root is `#![cfg(target_os = "linux")]`, so on the macOS describe/host build the crate is empty. The generated upstream workspace still includes the module in `describe`, `test`, `macos-*`, `ios-*` and `windows-*` members while resolving all targets together. The module therefore needs a cross-target `#[native_module("nsh-global-menu")]` root with Linux implementation/stubs behind it, or upstream's target filtering needs to exclude it from the all-target describe/workspace path. The app-side wiring was reverted from this branch rather than hidden behind a fake.

Upstream 0.8 test `OpenOptions` also no longer has the old fork's `tray` / `global_menu` booleans. `modules` fakes are the plausible test seam, but they could not be proved because the real module does not compile into the generated workspace as above.

## Adaptations committed on this branch

| commit | reason |
|---|---|
| `42d1d098` | point the dry-run pin at `line/0.8.0` `fc94695` |
| `bbd5bfb` | forward `clearSelection()` and `selectAll()` in the app's custom `InputRef` wrapper objects; upstream `ViewRef` now requires them |
| `35ff29c` | treat the startup TIN read as fresh when upstream 0.8 reports initial window focus; fixes the duplicate startup account reads |
| `4ed8d6b` | update the PIN test: headless upstream now carries platform select-all, so Mod+A really selects the code |
| `76d0e37` | type directly in the row amount input; upstream no longer treats a plain input itself as a pressable ancestor in the test driver |
| `fc5a6ac` | keep `hideOthers`/`showAll` roles in the locked macOS app menu, which upstream `f49b2724f` requires before it recognizes the app menu as complete |

## Failure table

“Fixed” means the same focused file passed after the adaptation. “Open” means no honest app-side adaptation was found in the dry run.

| failure | first error / evidence | class | result |
|---|---|---|---|
| `screens/taxpayer/tinsRefresh.test.tsx:32` — at start the account is asked once; after Activate; opening Fix (3 tests) | expected 1 `account_tins(0)` read, got 2 | upstream behavior change: initial window focus is now reported where the old line did not report it | fixed by `35ff29c` |
| `screens/taxpayer/tins.test.tsx:48` — fix row opens the account link | expected 1 read, got 2 | same initial-focus behavior | fixed by `35ff29c` |
| `ui/pincells.test.tsx:102` — phone and desktop Mod+A cases (2 tests) | expected `"12349"`, got `"9"` | test written for old headless behavior; upstream standard menus/headless keyboard now perform select-all | fixed in the test by `4ed8d6b` |
| `screens/form/FormPageRowDelete.test.tsx` — phone row amount | no pressable view matches `id:fp-txtATCAmt2` | test pressed a plain input unnecessarily; upstream press resolution does not treat the input itself as a pressable ancestor | fixed in the test by `76d0e37` |
| `shell/desktop/desktop.test.tsx` — 13 tests with `Error: not a function` at `shell/desktop/actions.ts:48` or `shell/chrome.ts:26` | `Tray.available()` / `Menu.inGlobalMenu()` absent | old-fork API absent upstream | open on `nsh-global-menu` |
| `shell/desktop/hotkeyRecorder.test.tsx` — recorder test | same `trayShows` failure at `shell/desktop/actions.ts:48` | old-fork API absent upstream | open on `nsh-global-menu` |
| `shell/desktop/keysRecorder.test.tsx` — 3 tests | same `trayShows`/`Menu.inGlobalMenu` failure | old-fork API absent upstream | open on `nsh-global-menu` |
| `shell/menuRow.test.tsx` — 3 tests | `Menu.inGlobalMenu` failure at `shell/chrome.ts:26` | old-fork API absent upstream | open on `nsh-global-menu` |
| `shell/narrow.test.tsx` — narrow Windows/Linux menu | `Menu.inGlobalMenu` failure at `shell/chrome.ts:26` | old-fork API absent upstream | open on `nsh-global-menu` |
| `shots/desktop.test.tsx` — 3 tests | `Tray.available` failure at `shell/desktop/actions.ts:48` | old-fork API absent upstream | open on `nsh-global-menu` |
| `shell/desktop/desktop.test.tsx` — macOS Cmd+Q locked case | `mod+h had no effect in 15000 ms` | upstream standard application-menu completion (`f49b2724f`) added a parallel standard app menu because the locked menu lacked `hideOthers`/`showAll` | the duplicate real-macOS menu is fixed by `fc5a6ac`; the headless test remains open because hiding still calls missing `Tray.available()` |
| `screens/auth/gate.test.tsx:531` — phone and desktop Change-email selection (2 tests) | expected `"x"`, got `"juana@example.comx"` | upstream input selection/focus behavior change; relevant upstream commits include `ae5bf454` (headless selection ordering) and `d4518d806` (stale selection sets dropped). `selectAll()` and a second-turn selection both still failed | open |
| `screens/auth/gate.test.tsx` — after Resend, six digits typed with no tap | `id:frame` never showed in 15 s | upstream focus behavior around re-shown code boxes; exact commit not isolated | open |
| `screens/taxpayer/tins.test.tsx` — owner change clears old chips | `id:tp-tin-status-state` never showed in 5 s after the owner flip | upstream focus/lifecycle/menu behavior change; exact commit not isolated | open |
| `screens/home/home.test.tsx:72` — desktop width 700 compact rows | expected no wide TIN line, got it | upstream layout measurement/window-width behavior change; exact commit not isolated | open |
| `shots/ffbugs.test.tsx` — 3 narrow date-shot tests; `shots/ffdates.test.tsx` — 2; `shots/ffperiods.test.tsx` — 2 | no pressable view matches the narrow date field (`id:fp-...#date` or range end) | upstream component/test-driver pressability or layout behavior change; exact commit not isolated. This is not the same as the fixed row-amount test because the date sheet genuinely needs a press | open |
| `shots/ffrowline.test.tsx` — Check anchor | `text:/needs? attention/` did not go away in 15 s | upstream timing/focus/layout behavior change; exact commit not isolated | open |

## macOS real-window run

Run once at `76d0e3798efcdedffc331a941fd0e281ca43f5d8` with a scratch database; the short visual verification of the menu fix ran at `fc5a6acaaab4267c6f397ae19a35bb54692970a2` (the report itself is uncommitted at that point). Evidence is committed in `docs/proof/nsh-080/app-run/`.

Visible results:

- Before adaptation, the locked/sign-in surface showed two adjacent eBIRForms menus. Cause: upstream `f49b2724f` now completes application menus with the platform standard menu unless the first menu has the standard app-menu roles. Fixed by `fc5a6ac`; the rerun showed one menu with About, Hide eBIRForms, Hide Others, Show All and Quit.
- Unlocked menus looked correct: eBIRForms, File, Edit, View, Window, Help, Profiles.
- Fast typing TIN `000123453` in the digit cells reordered digits (`001234530` in the pre-fix proof run; an earlier probe also produced `530001200`). Cause isolated to upstream `4ec4ee2b629dc2e50a2b4cc8667b7f63d8690a43` selection-before-text ordering; the app had copied the pre-fix OTP caret rule. Fixed app-side in `nsh/ui/fields.tsx`; proof and the driver-fidelity limit are in `docs/proof/nsh-080/tin-burst.md` with before/after GIFs.
- Print preview opened correctly as a separate `BIR Form 2551Q` window and rendered the two-page demo sheet. The Window menu listed the main and preview windows and refocused the preview correctly.
- The real Lock app action returned to the sign-in page, as the app's own tests expect. The debug owner-lock page rendered PIN/account/Face ID UI; the preview was closed by then.

## Building this branch on Windows

The app branch is `kit/nsh-080-dry-run`. The kit is `hexuria/nsh` `line/0.8.0` at exactly `fc94695ccd0ef18cb93ed7e6b89d59ea9bc9ee1f`. Build the CLI without the agent feature (its default features):

```powershell
git clone https://github.com/hexuria/nsh.git C:\w\nsh
Set-Location C:\w\nsh
git checkout fc94695ccd0ef18cb93ed7e6b89d59ea9bc9ee1f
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

## Mechanical pin-PR blockers found today

1. Fix or repackage `hexuria/nsh-global-menu` so its `#[native_module]` root exists when upstream builds/describes non-Linux targets; then wire it with `dependencies` + `targets: ["linux"]` and replace `Menu.inGlobalMenu`/`Tray.available` through a small reactive app wrapper.
2. Decide the correct adaptation for upstream input selection/focus ordering in the sign-in email field and code cells. The fast-TIN reordering itself is fixed app-side; the remaining driver gap is that the kit macOS synthetic typing path cannot reproduce real keyboard ordering (issue text in `docs/proof/nsh-080/tin-burst.md`).
3. Investigate the narrow date-touch pressability failures and the width/measurement regression before the pin move.
4. Re-run the desktop/tray/menu suites after the module works; current failures mostly mask whatever upstream standard-menu behavior remains underneath.
