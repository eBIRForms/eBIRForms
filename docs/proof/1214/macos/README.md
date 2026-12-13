driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1214 — macOS print preview: page 1 paired, every page pictured

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the web sheet at the branch's base, recipes copied in untracked and removed after)
- AFTER: `f9ec746e06654fa11fa849688e57c5a1e230d6c1` (feat/canvas-1601fq)

## Suite results (just e2e macos)

- `canvas-1601fq-suite`: 4/4 pass (after lane)
- `p718-suite`: 2/2 pass (after lane)
- `canvas-1601fq-before-suite`: 3/3 pass (before lane, no scroll steps)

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
