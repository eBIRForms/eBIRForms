driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1213 — macOS print preview: page 1 paired, every page pictured

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the web sheet at the branch's base, recipes copied in untracked and removed after)
- AFTER: `acd615f28be2f35ff120afa9caa4f0b009d95b6c` (feat/canvas-2550m)

## Suite results (just e2e macos)

- `canvas-2550m-suite`: 4/4 pass (after lane)
- `p718-suite`: 2/2 pass (after lane)
- `canvas-2550m-before-suite`: 3/3 pass (before lane, no scroll steps)

## Pairs in this folder

- `pair-100-p1.png`
- `pair-fit.png`

Web sheet left, canvas right, same scale. Page 1 is paired; every page of the sheet is pictured by the
after-lane shots in this folder. The before lane ran the branch's own macOS sheet recipe, which ends at
page 1: no scroll step, no key step, no coordinate input anywhere in the run — checked in every receipt.
Lower regions are not paired on macOS because the web sheet's WKWebView accepts neither the pinned driver's
targeted scroll (the node is not scrollable) nor its targeted key input (the node cannot receive native
focus), and fixed-coordinate input is not allowed.

run date (Manila): 2026-12-12
