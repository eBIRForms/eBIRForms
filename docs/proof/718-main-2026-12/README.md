driver: gpui-agent-cli 0.5.0

# PR #718 carried into main — the 2551Q print preview drawn by the native NSH Canvas

Proof for the merge of `origin/main` into `spike/nsh-html` (merge commit plus the
adaptation commits on top), macOS, 10 December 2026. BIR Form 2551Q's print
preview, driven end to end with `python3 scripts/e2e macos` suites and
gpui-agent recipes only — no fixed taps, no osascript, no CGEvent. The app ran
with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`
on scratch databases; the demo taxpayer Juana Santos (TIN 000-123-453-00000)
and invented values only.

## What you see

`canvas/` is the merged tree as it ships: the static sheet HTML is parsed in
Rust (`sheetdoc`) and drawn with an NSH Canvas — no WebView. `webview/` is the
same window, same draft, same machine minutes later with the canvas gate
flipped off in a throwaway edit (never committed), so main's WebView path shows
for comparison. Both at Fit width and at 100%, light and dark.

- `canvas/fit-light.png`, `canvas/100-light.png`, `canvas/fit-dark.png`, `canvas/100-dark.png`
- `webview/fit-light.png`, `webview/100-light.png`, `webview/fit-dark.png`, `webview/100-dark.png`
- `opening.mp4` — 30 s screen recording (under the 90 s limit) of opening the
  preview on the native canvas: fp-print, the window, the sheet painting at Fit
  width, zoom to 100%, back to fit. Recorded with `screencapture -V` while the
  `p718-video-suite` e2e suite drove the window.

## How it was driven

- `agent-recipes/e2e/p718-suite.json` — data-plane setup (demo taxpayer, scratch
  2551Q Q1 draft) then `p718-proof.json`: open the preview, wait for
  `print-sheet-loaded`, screenshot at Fit and 100%, switch the theme with the
  title bar's `tb-theme` (in place, so the preview stays open), screenshot both
  again. `e2e p718-suite on macos: 2 pass`.
- `agent-recipes/e2e/p718-video-suite.json` — fresh Q2 draft, same open, for the video.
- WebView comparison: the gate line flipped to `false` locally, app restarted,
  same window driven by hand with gpui-agent (press/screenshot); the WebView
  paints seconds after load, so its shots are of the same window once painted.

## Notes

- The canvas and the WebView agree box for box: barcode, TIN, letterspaced
  caps, the amount grids. The canvas paints at load; the WebView needs seconds.
- Dark mode darkens the chrome and the desk; the paper stays white on both
  paths, as a printed sheet should.
- `canvas/receipt.json` — the e2e runner's receipt of the canvas proof run.
