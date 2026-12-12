driver: gpui-agent-cli 0.5.0

# Proof for PR #1204 — BIR Form 2200-S (`feat/canvas-2200s`)

Merges `#1183`, `#1197`, and `#1202` (`feat/canvas-field-lines`).

## Splittable-box check (`#1202`)

BIR Form 2200-S has **no** editable plain-text box that wraps onto two lines in HTML:
- `p1c97` (`txtTaxAgentNo`, `157.8pt × 17.0pt`) is disabled in the official HTA and hidden in `forms/schema-overrides.json`.
- `p2c108` (Schedule 1 Others row 2 description, `140.31pt × 17.22pt`) has `inset: 0.48pt 0.48pt 1.44pt 20pt` -> inner height `15.30pt < 15.55pt` (`PLAIN_WRAP_MIN_HEIGHT_PT`), so `fit_plain_text` truncates instead of wrapping onto two lines.

## Suites (Linux)
- `canvas-2200s-before-suite`: 3/3 pass (with `canvas-2200s-sheet-macos-web.json` variant).
- `canvas-2200s-suite`: 4/4 pass.
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass.

## Before / After pairs (HTML beside Canvas)

The HTML (before) captures were retaken on the reference commit `bbda88e97` (the shared base, no form canvas markers except 2551Q) with this branch's recipes; run linux-20261212-205803.

![Pair Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/pair-fit.png)

![Pair 100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/pair-100-p1.png)

![Pair 100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/pair-100-p2.png)

## 400% Boxed-digit & Amount Crops (equal scale & width)

![Page 1 Date / Amended / Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p1-date-amended-sheets.png)

![Page 1 TIN & RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p1-tin-rdo.png)

![Page 1 ZIP Code](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p1-zip.png)

![Page 1 Part III Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p1-part3-amounts.png)

![Page 2 TIN & Taxpayer Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p2-tin-name.png)

![Page 2 Schedule 1 Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/779b793abcce3062b1e6e47516f896aea81c9a4c/docs/proof/1204/crop-p2-sched1-amounts.png)
