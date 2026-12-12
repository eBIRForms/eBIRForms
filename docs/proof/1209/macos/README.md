driver: gpui-agent-cli 0.5.0

# 1801 print preview on the native canvas — macOS proof (#1209)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch's recipe files copied in untracked and removed after)
- AFTER: `2dd8feccb83b1aac84f9ec4922ca2fdb0db89854` (feat/canvas-1801)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1801-before-suite | before | 3 pass |
| canvas-1801-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

## Recipe additions (macOS portability, minimal diffs)

On macOS the Part IV deduction fields sit below the mounted window of the form page's virtualized list at 1200x800: `wait_until` does not scroll, so `part4-ready` timed out, and the plug's scroll only clears a floating cover, it does not hunt for an unmounted target. Linux mounts them and is unchanged.

- `canvas-1801-fill-macos.json` (new): the fill with `part4-ready` waiting on `txtRealProp_A` (the first field of Part IV), then a `scroll-part4` step (`scroll form-scroll dy 1400`) and a `fam-ded-ready` wait before the two deduction type steps.
- Both suite files wire it as the fill entry's per-target variant in one added key each: `"macos": "canvas-1801-fill-macos.json"`. The shared `canvas-1801-fill.json` is byte-identical to upstream; Linux keeps the original recipe with no scroll.

The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before-100-p2 here.

## What the pictures show

pair-1801-fit.png and pair-1801-100-p1.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, one per boxed digit row: the date-of-death comb with the sheets comb and the ATC text "ES 010", the hyphen-separated TIN comb with the RDO comb, the amount combs of items 16 to 24 with their decimal-point cells and the bold 6.0% rate cell, and the empty Part III payment combs. In the negative amounts (items 16, 19, 20, 22, 24) the minus sign sits in the comb cell immediately before the first digit exactly as in the web view. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. 1801 has no editable tall box, and no field value takes more than one line or is cut at its box in either rendering.
