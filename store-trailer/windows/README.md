# Windows Store trailer media for issue #573

Source branch: `wip/store-trailer-pre` head `596e6ef19c358709ef64a653bd532da5c3db30ce`, tree `51ddec876d467567d923268037f7fd3c8d1bf168`.
Suite: Windows `store-trailer`, 14/14 recipes passed in one continuous mock-account session from the first page through print preview.

## Capture environment and formats

- Host display: 1920x1080 at 100% scale (DPI 96).
- The app was restored and run maximized; only gpui-agent/the project's e2e runner drove it. No synthetic OS input drove the walk.
- `ffprobe: codec=h264 width=1920 height=1080 fps=30/1 duration=60.267s`.
- `store-thumbnail.png` is an exact 1920x1080 PNG taken at 59.185 seconds, on the print preview.
- The trailer was trimmed to open on the maximized first page and end held on print preview.
- Mock/invented taxpayer data only; no production relay, account server, BIR endpoint, store page, or Partner Center submission was used. Nothing was queued or sent.

## Files

| file | bytes | sha256 |
|---|---:|---|
| `store-trailer.mp4` | 1934342 | `268ecf6e31dcfd3a80f23490dadfde6f298c2f78b98319a32857cb7f74b2f36d` |
| `store-thumbnail.png` | 543674 | `db7fcb4fd6ea1fe11fb45fbdeaf3d779290482573890c653abd35ba2fc43f442` |
| `ffprobe.txt` | 70 | `f787123ab3d4cbc3f8113cf35aa04a93ff987e50c5640bf27a41a6a9ba6c97a6` |
| `sheet-1.png` | 131895 | `49aab8505b13a27d186b14a8f4cca92a43adfba47a3d3952d306725df8d90619` |
| `sheet-2.png` | 213275 | `a7cc1012b9066095dbbb7d7da7d0be1d76a99440163a45fb33e32dc13f32b943` |
| `sheet-3.png` | 158109 | `3af16ef61e47f9628b3b05057b259a74b15a1f881b25fb18202cef6bbb5e1731` |
| `sheet-4.png` | 202657 | `f531087bf8d0211be8f6edd82af10b3fb7d1084d5b4fc4ecedbe86a3b80e405b` |

## Frame review

All 60 one-frame-per-second review frames were inspected through the four `sheet-*.png` contact sheets. No blank frame, debug mark, cursor jump, foreign window, or desktop-behind-the-app frame appears. The maximized app is recorded with the ordinary Windows taskbar visible. Visible product toasts are: the taxpayer-added guidance toast, the forms-updated toast, and the validation/attention toast. The invented mock email address and the invented mock six-digit sign-in code are visible during sign-in; the device PIN is masked. No real code, password, PIN value, secret, production taxpayer, or local path is visible. The OS cursor is not drawn in the capture.
