# PR #674 Android proof

Proof for `hexuria/buwiz-forms` PR #674 at verified head `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4`, with NSH pinned at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`.

Driver: **gpui-agent-cli 0.5.0** for semantic waits, presses, typing, snapshots and assertions; `adb` for screenshots, screen recordings, Android Home/rotation, the emulated cutout overlay, and the one native Paste-menu tap. The semantic smoke recipe is `recipe.json`. The fuller shell driver used on the emulator is in `scripts/`; it is a proof driver, not app code.

## Safety and provenance

See `evidence/environment.txt`.

- Runtime safety environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`.
- Sign-in was intentionally ON: no `BIR_AUTH_BYPASS`.
- Account and server URLs were loopback `http://127.0.0.1:3008` through `adb reverse`; nothing was configured for `account.buwiz.com` or the production account server.
- Scratch database only: `test-data/pr674.db`; invented taxpayer `E2E SMOKE TAXPAYER`, TIN `000111240`, invented address/amounts.
- `show_touches` was on for the recordings.
- One build folder for this checkout: `~/BuwizNsh/target-nsh-pr674`.

`evidence/mock-account-674.log` is the loopback mock excerpt for this run: it listens on `127.0.0.1:3008`, receives `POST /auth/email/start`, prints the code for `juana+674@example.com`, then receives `/auth/email/verify`, `/oauth/token` and `/me` requests. No non-loopback account server was used.

## Results

| Item | Result | Evidence |
|---|---|---|
| 1. Sheets in light and dark | **PASS visually** | Profile RDO: `02-profile-rdo_code-sheet-{light,dark}-*.png`; profile ZIP: `02-profile-zip_code-sheet-{light,dark}-*.png`; form RDO: `03-form-rdo-sheet-{light,dark}-*.png`; birth date: `04-birth-sheet-{light,dark}-*.png`; recordings `02-sheets.mp4`, `03-form-rdo.mp4`, `04-birth-sheets.mp4` |
| 2. Navigation strip colour | **PASS visually** | `04-nav-strip-light-form.png`, `04-nav-strip-dark-form.png`, `evidence/nav-analysis.txt` |
| 3. Landscape with cutout | **PASS visually** | `07-landscape-cutout.png`, `07-landscape-cutout.mp4`, `evidence/cutout.txt` |
| 4. OTP long-press + Paste | **PASS** | `01-otp-longpress-paste-menu.png`, `01-otp-pasted.png`, `01-otp-paste.mp4` |
| 5. Decimal pad background/foreground | **PASS** | `05-money-before-background.png`, `05-money-backgrounded.png`, `05-money-after-foreground.png`, `03-form-money.mp4`, `evidence/money.txt` |
| 6. No `USE_BIOMETRIC` | **PASS for the app configuration and visible path; literal dev-host caveat** | `evidence/biometric.txt` |

### Sheets

In both light and dark mode, the bottom sheets opened with their title, search/input row and result/input content visible above the Android keyboard or keypad. The birth-date sheet stayed open after invalid input `02/30/2035` and showed the refusal sentence with the input row and Done control visible while the keypad was up.

The proof does not claim a separate unfiltered-list scroll-to-last-row capture; it proves the keyboard-inset requirement with the search field and reachable result rows visible above the keyboard in both modes.

The scratch profile initially had RDO 039 for the profile-sheet proof. Because a form hides/locks a profile-filled RDO instead of showing its picker, that one scratch profile field was cleared in the scratch database after the profile evidence was captured, the app was restarted, and the existing draft was reopened; the form then showed its RDO picker. This was test-data setup only, on the scratch database.

### Navigation strip

The bottom app navigation band renders light in light mode and dark in dark mode, with Home/Forms/Filings/Calendar visible and correctly separated from the Android system navigation bar. The pixel probe in `evidence/nav-analysis.txt` records the light/dark strip colours.

### Landscape with cutout

The hole-cutout overlay was enabled (`[x] com.android.internal.display.cutout.emulation.hole` in `evidence/cutout.txt`). In landscape the window manager reported `ROTATION_90` and the current focus was `com.longbridge.nsh.host/com.longbridge.nsh.DevActivity`. The screenshot shows the home content and navigation laid out without being hidden under the side system-navigation/cutout band. Portrait and the overlay were restored afterwards.

### OTP paste

Long-pressing the OTP input showed the native Paste action while the clipboard contained the mock sign-in code. Paste landed, the code was accepted, and setup continued. Android's native Paste menu did not appear in `uiautomator dump` on this emulator even while visibly open, so after capturing it the driver used the documented physical tap at the menu position; `01-otp-paste.mp4` shows the tap and result.

### Decimal background/foreground

In form 2551Q, item 16 held `500.25` and item 15 held `1234.5`. Android Home backgrounded the same activity; starting the activity again brought the same task forward. After foregrounding, both values were still present, the calculated item 18 accessibility label was `Total Tax Credits/Payments: 1,734.75`, and the decimal keypad was visible. The host does not advertise `system.background`/`system.foreground` to gpui-agent, so the proof used the real Android Home key rather than the unavailable semantic shortcut.

### Biometric path

The app's `nsh/nsh.json` has no `deviceAuth`/biometric opt-in. The pinned NSH packaging code defaults that flag off and emits `android.permission.USE_BIOMETRIC` only when an app opts in. No biometric button or system biometric prompt appeared during this Android proof.

Literal caveat: the generic `NshDev.apk` development host used for emulator development does declare `USE_BIOMETRIC`, because NSH's `run.rs` builds that host to run any app and therefore enables the permission there. This is not the app package configuration. The exact facts and the unsuccessful package-artifact attempt are recorded in `evidence/biometric.txt`; if the gate means the literal string must be absent even from the generic development host, this item is a fail.

## Evidence layout

- `shots/` — screenshots named by proof item and mode.
- `video/` — screen recordings with taps shown.
- `evidence/` — small text extracts for environment, mock sign-in, money assertions, nav pixels, cutout state and biometrics.
- `scripts/` — the proof driver and helper builders.
- `recipe.json` — gpui-agent-cli semantic smoke recipe.
- `logs/` and `run/` are local working artifacts and deliberately ignored: their raw tool output can contain machine-local absolute paths.
