driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1218 — macOS print preview: page 1 paired, every page pictured

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the web sheet at the branch's base, recipes copied in untracked and removed after)
- AFTER: `1f187e6853f28150e63290598756e83f961c9553` (feat/canvas-1701ms)

## Suite results (just e2e macos)

- `canvas-1701ms-suite`: 4/4 pass (after lane)
- `p718-suite`: 2/2 pass (after lane)
- `canvas-1701ms-before-suite`: 3/3 pass (before lane, no scroll steps)

## Pairs in this folder

- `pair-100-p1-top.png`
- `pair-fit.png`

Web sheet left, canvas right, same scale. Page 1 is paired; every page of the sheet is pictured by the
after-lane shots in this folder. The before lane ran the branch's own macOS sheet recipe, which ends at
page 1: no scroll step, no key step, no coordinate input anywhere in the run — checked in every receipt.
Lower regions are not paired on macOS because the web sheet's WKWebView accepts neither the pinned driver's
targeted scroll (the node is not scrollable) nor its targeted key input (the node cannot receive native
focus), and fixed-coordinate input is not allowed.

run date (Manila): 2026-12-12
