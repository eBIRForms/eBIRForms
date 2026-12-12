driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1206 — macOS print-preview pairs

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the web sheet at the branch's base)
- AFTER: `14d00c323aa9e1a926e9646b6101e1ca740360c6` (feat/canvas-1706)

## Suite results (just e2e macos, after lane at the AFTER commit)

- `canvas-1706-suite`: 4/4 pass
- `p718-suite`: 2/2 pass

## Pairs in this folder

- `pair-fit.png` — fit-to-window, web sheet left, canvas right
- `pair-100-p1.png` — page 1 at 100%, web sheet left, canvas right

`pair-1706-fit.png` and `pair-1706-100-p1.png` are the earlier single-region pairs kept for reference.

## Why there is no page-2 pair on macOS

The macOS web sheet is a WKWebView whose node carries no scroll flag, so the pinned driver's targeted
scroll is refused, and the only remaining movement the driver offers is fixed-coordinate input, which the
conductor ruled out. The macOS before-suite variant and its suite key were removed with the page-2 shots
taken through it. Every page appears in a 100% pair on Linux (top level) and Windows; the macOS after-lane
pictures for every page (`after-fit.png`, `after-100-p1.png`, `after-100-p2.png`) are in this folder.

run date (Manila): 2026-12-12
