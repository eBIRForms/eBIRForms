# Windows Store trailer proof (issue #573)

Generated from `wip/store-trailer-pre` head `06198ae7b03f24eba0a445bb8648634a05b41b61` (tree `8b051df61d1925387cd1050640b2484bef2cc872`).

## Result

`store-trailer.mp4` is one continuous mock-account walk from the first page to the print preview. The unmodified e2e runner drove the app through gpui-agent; no synthetic OS input drove the walk. The suite passed 14/14 recipes. The trailer starts on the maximized first page and ends on the print preview.

`ffprobe: codec=h264 width=1920 height=1080 fps=30/1 duration=77.967s`

`store-thumbnail.png` is an exact 1920x1080 PNG taken at 77.467 seconds on the print preview.

## Capture method

The bed display is 1920x1080 at DPI 96 (100%). ffmpeg recorded the full bed with gdigrab at 30 fps with the OS cursor not drawn. Because a maximized Windows app occupies the 1920x1040 work area above the taskbar, encoding crops that app area (`crop=1920:1040:0:0`) and scales it to the required 1920x1080 output. No taskbar pixels remain in the deliverable.

Safety configuration: mock accounts, invented taxpayer data, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`, and `BIR_AUTH_BYPASS` absent. Nothing was queued, sent, filed, or uploaded; there was no production relay, production account, real BIR connection, or Partner Center action.

## Frame review

All 78 one-frame-per-second review frames were inspected. No Windows taskbar, foreign window, debug mark, cursor jump, blank frame, desktop behind the app, real secret, production taxpayer, or local path is visible. The PIN is masked. The invented mock email address and mock sign-in code are visible during sign-in, as approved. Product toasts appear only transiently where the actions naturally raise them; each is waited out and is gone before the walk moves on. The final frames hold the print preview.

## Files

- `store-trailer.mp4` SHA-256 `1cf9b2654c9e8a9e3a899864c39e8596e3455679d155fa5734ef671ed6144962`
- `store-thumbnail.png` SHA-256 `4326c3ad68e85af3628fa91eaec9fff53557b9bf4f1ce8b6a2cead9fb32cd4ec`
- `ffprobe.txt` exact checker output
- `sheet-1.png` through `sheet-4.png` contact sheets of all one-second review frames
