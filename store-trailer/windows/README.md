# Windows Store trailer proof (issue #573)

Generated from `wip/store-trailer-pre` head `69c8323e0266a3dbf1a27879bd9c0fa5841b811a` (tree `b830591895055180846232529344bab4441a37de`).

## Result

`store-trailer.mp4` is one continuous mock-account walk from the first page to the print preview. The unmodified e2e runner drove the app through gpui-agent; no synthetic OS input drove the walk. The suite passed 14/14 recipes. The trailer starts on the maximized first page and ends on the print preview.

`ffprobe: codec=h264 width=1920 height=1080 fps=30/1 duration=78.200s`

`store-thumbnail.png` is an exact 1920x1080 PNG taken at 77.685 seconds on the print preview.

## Capture method

The bed display is 1920x1080 at DPI 96 (100%). ffmpeg recorded the full bed with gdigrab at 30 fps with the OS cursor not drawn. The bed could not raise its display to 1920x1120 (the video device rejected that mode), and uniform scaling to 1080 high would have cropped real side UI. Encoding therefore keeps the exact 1920x1040 app pixels unscaled and pads 20 pixels top and bottom in the app background colour (#F4F3F6). Proportions are exact and no taskbar pixels remain. The checker refuses non-uniform scaling.

Safety configuration: mock accounts, invented taxpayer data, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`, and `BIR_AUTH_BYPASS` absent. Nothing was queued, sent, filed, or uploaded; there was no production relay, production account, real BIR connection, or Partner Center action.

## Frame review

All 78 one-frame-per-second review frames were inspected. No Windows taskbar, foreign window, debug mark, cursor jump, blank frame, desktop behind the app, real secret, production taxpayer, or local path is visible. The PIN is masked. The invented mock email address and mock sign-in code are visible during sign-in, as approved. Product toasts appear only transiently where the actions naturally raise them; each is waited out and is gone before the walk moves on. The final frames hold the print preview.

## Files

- `store-trailer.mp4` SHA-256 `8f52022791f8c0692a261ad13b71d8f256ac96ce26a2e0b6e8532b1c2925bf7f`
- `store-thumbnail.png` SHA-256 `443c72615988803f58ba50d2d7efbd01896897c1797736e71bba54c52a213e9b`
- `ffprobe.txt` exact checker output
- `sheet-1.png` through `sheet-4.png` contact sheets of all one-second review frames
