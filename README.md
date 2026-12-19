# Print preview: clipped continuation strips

Captured from a debug build of `fix/preview-clip-ops` (23bbe6cc9) with the test driver on, scratch data only
(made-up sample taxpayers), macOS.

- `pair-1702Q-2025Q2.png`, `pair-1801-09152025.png`, `pair-2550Q-122025Q1-schedules.png`: the continuation page
  whose strip the sheet clips (its group clip), preview beside the native PDF of the same draft (the preview's own
  Save as PDF). Top: both pages, the strip region marked. Bottom: that region at full resolution, preview above PDF.
  Preview at 85% zoom on a 2x screen, scaled to the PDF render (192 dpi).
- `strip-<sample>-preview.png` and `strip-<sample>-pdf.png`: that region alone, from the preview and from the PDF.
- `previews-opening.mp4`: six drafts whose strips are clipped (1702Q, 1801, 2550Q schedules, 1706, 2000, 1701MS)
  open their print preview and scroll through every page; the preview window alone, about 3 frames a second,
  played at 6.
