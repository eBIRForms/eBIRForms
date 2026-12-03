# Microsoft Store assets, retaken from 1.0.0 (issue #573)

The ten screenshots, the trailer and the thumbnail for the Store listing,
retaken from the 1.0.0 build with the app's own test driver.

## Machine facts (read first)

- The build machine's display is an IddSampleDriver virtual monitor at
  **1600x1200**; it cannot do 1920x1080. No display-driver or registry
  changes were made and nothing is interpolated or scaled.
- Windows clips any window to the screen, so the largest client area the
  app window can hold here is **1604x1080**. Every screenshot is a true,
  unscaled window-content capture at exactly 1604x1080, taken through the
  gpui-agent viewport (`viewport 1604x1080` is the first step of the
  suite). The Store accepts any screenshot of at least 1366x768, so
  nothing is lost.
- The trailer and `07-print.png`/`thumbnail.png` are **desktop-region
  captures at 1600x1080** (the capture area may not extend past the
  1600-pixel desktop, and the app window is 1604 wide, so the rightmost
  four pixels of the window fall outside the recorded region).
- `07-print.png` and the trailer's print-preview passage show the print
  preview window. The preview is a separate window; the driver's
  window-content screenshots always capture the main window, so this one
  asset is a frame of the desktop recording at the moment the preview is
  fully rendered - the same pixels a reviewer would see on the machine.
- Machine scale 100%. Data: the invented taxpayer STORE DEMO TAXPAYER,
  TIN 111-111-114-00000 (check-digit valid, invented), address
  1 INVENTED ST, RDO 040 - no real TIN, name or address anywhere. The
  build is a test build that files nothing (mock accounts,
  BIR_SFTP_DRY_RUN=1, EBIR_TEST_ENV=1).

## What each asset shows

| file | state |
|---|---|
| 01-first-run.png | First launch of 1.0.0: "Who will use eBIRForms on this computer?" - the solo/helper choice, followed by the new-taxpayer name entry. |
| 02-main.png | Home after setup: the taxpayer chip, the recent return in the sidebar. |
| 03-forms.png | Form library: the new-return chooser with 2551Q picked. |
| 04-form.png | BIR Form 2551Q open at Return details, first fields filled. |
| 05-form-totals.png | Part II - Total Tax Payable: items 21-24 with TOTAL AMOUNT PAYABLE. |
| 06-validation.png | Check result: the attention state listing what blocks the return. |
| 07-print.png | The print preview window: the official 2551Q sheet rendered with the invented data (desktop frame, see machine facts). |
| 08-calendar.png | The calendar screen with the taxpayer filing view. |
| 09-profile.png | The taxpayer profile: registered name, TIN, branch, tax types. |
| 10-main-dark.png | Home again in the dark theme. |
| trailer.mp4 | H.264, 1600x1080, 30 fps, 57 s. The same walk the screenshots show, from the first-run page to the print preview, trimmed to open on the app maximized. |
| thumbnail.png | A 1600x1080 PNG frame of the print preview moment. |

## How they were taken

Everything is driven by the project's own test driver only - no synthetic
OS input at any point:

    just e2e windows store-shots --accounts mock

The suite (`agent-recipes/e2e/store-shots.json`, fourteen recipes) signs in
with the mock account, creates the invented taxpayer, walks the app to each
screen and takes each window-content screenshot at the viewport size. The
run used here passes all fourteen recipes (evidence under
`proof-logs/573/final4` on the build machine). The trailer was recorded
with the machine's own ffmpeg gdigrab recorder while the same recipe drove
the app, then trimmed; no frame was edited.

Every frame was looked at before upload. Captions and the trailer title
stay as they are in the listing.
