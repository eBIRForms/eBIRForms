# Windows Store trailer proof (issue #573)

Generated from `wip/store-trailer-pre` head `9467cf559ca579fb7064717ab198ff008dc5192d` (tree `3422c12ab78f5e05189f4ed3a48616fb44ca95cc`).

## Result

`store-trailer.mp4` is one continuous mock-account walk from the first page to the print preview. The unmodified e2e runner drove the app through gpui-agent; no synthetic OS input drove the walk. The suite passed 14/14 recipes. The trailer starts on the maximized first page and ends on the print preview.

`ffprobe: codec=h264 width=1920 height=1080 fps=30/1 duration=77.967s`

`store-thumbnail.png` is an exact 1920x1080 PNG taken at 77.467 seconds on the print preview.

## Capture method

The bed display is 1920x1080 at DPI 96 (100%). ffmpeg recorded the full bed with gdigrab at 30 fps with the OS cursor not drawn. The bed could not raise its display to 1920x1120 (the video device rejected that mode), and uniform scaling to 1080 high would have cropped real side UI. Encoding therefore keeps the exact 1920x1040 app pixels unscaled and pads 20 pixels top and bottom in the app background colour (#F4F3F6). Proportions are exact and no taskbar pixels remain. The checker refuses non-uniform scaling.

Safety configuration: mock accounts, invented taxpayer data, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`, and `BIR_AUTH_BYPASS` absent. Nothing was queued, sent, filed, or uploaded; there was no production relay, production account, real BIR connection, or Partner Center action.

## Frame review

All 78 one-frame-per-second review frames were inspected. No Windows taskbar, foreign window, debug mark, cursor jump, blank frame, desktop behind the app, real secret, production taxpayer, or local path is visible. The PIN is masked. The invented mock email address and mock sign-in code are visible during sign-in, as approved. Product toasts appear only transiently where the actions naturally raise them; each is waited out and is gone before the walk moves on. The final frames hold the print preview.

## Files

- `store-trailer.mp4` SHA-256 `362a19c355824624c1b5aa565a6449ded05f1e442f64a511ffc093c39dd843e3`
- `store-thumbnail.png` SHA-256 `dca27a08468893d8a01c71fa29e3e2af1f4a7f9981a7dac1859109fd2126bd46`
- `ffprobe.txt` exact checker output
- `sheet-1.png` through `sheet-4.png` contact sheets of all one-second review frames
