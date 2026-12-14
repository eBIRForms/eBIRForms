driver: gpui-agent-cli 0.5.0

# Proof for PR #1197 (`feat/canvas-parser-word-spacing`)

New behavior: a justified line with word spacing is drawn to its full width (fills its width, as the HTML does), while sub-pixel PDF word-spacing noise (`|word-spacing| < 0.5pt`) stays on the single-call `fillText` path.

## 2551Q declaration paragraph (3-row 400% crop: HTML / base `2f2e92e65` / `#1197`)

Line 2 (`"pursuant to the provisions of the National Internal Revenue Code..."`, `word-spacing: 0.9778pt`) moves its word positions and right edge to match the HTML preview:

![2551Q declaration 3-row 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0c2a2b2062b89929655758cfb199df2286d9fe20/docs/proof/1197/crop-2551q-declaration.png)

## 1604C declaration paragraph (3-row 400% crop: HTML / without `#1197` / with `#1197`)

Lines 2 and 3 (`"knowledge and belief... issued under"`, `word-spacing: 0.5355pt`; `"authority thereof... (R.A. No."`, `word-spacing: 0.5455pt`) both move their word positions and right edges to match the HTML preview, proving the rule is generic and not tuned to 2551Q:

![1604C declaration 3-row 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0c2a2b2062b89929655758cfb199df2286d9fe20/docs/proof/1197/crop-1604c-declaration.png)

## 2551Q 20-picture comparison (`070d753ac` vs base `2f2e92e65`)

- **0/20 byte-for-byte identical**:
  - All 18 preview pictures differ exclusively on the single justified perjury-declaration line (`word-spacing: 0.9778pt`):
    - 100% views (`100-light`, `100-dark`, `canvas-100`, `keys-100`, `guide-off-press`, `guide-on`, `guide-click-preview`, `guide-click-tin-preview`, `guide-hover-outline`, `toolbar-info`): **4,383 px** at `y=797..806`
    - fit views (`fit-light`, `fit-dark`, `canvas-fit`, `keys-fit`): **5,676 px** at `y=902..912`
    - 120% views (`buttons-120`, `keys-120`): **5,980 px** at `y=943..953`
    - 80% views (`buttons-80`, `keys-80`): **3,040 px** at `y=649..656`
  - The 2 main-form-window pictures (`guide-click-form`: 8 px; `guide-click-tin-form`: 3,688 px) contain no canvas and differed only in form-window caret/scroll state between runs.
- No tracked 2551Q reference/golden picture is compared by any test (`docs/proof/716` untouched).
