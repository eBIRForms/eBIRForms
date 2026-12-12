driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1206 — macOS 100% page pairs proof

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the web sheet at the branch's base, recipes copied in untracked and removed after)
- AFTER: `14d00c323aa9e1a926e9646b6101e1ca740360c6` (feat/canvas-1706)

## Suite results (just e2e macos)

- `canvas-1706-suite`: 4/4 pass
- `p718-suite`: 2/2 pass

## 100% page pairs

- `pair-100-p1.png`
- `pair-100-p2.png`
- `pair-1706-100-p1.png`
- `pair-1706-fit.png`
- `pair-fit.png`

Web view left, canvas right, same scale, one pair per region the Linux folder pairs. The before lane's web
sheet is not a semantic scroller on macOS (a targeted scroll step is refused with "not scrollable"), so the
macOS before variant moves it with the same scroll op the Linux/Windows recipes use, delivered at the sheet's
center point — gpui-agent only, no OS input. Every page of the sheet appears in a 100% pair.

run date (Manila): 2026-12-12
