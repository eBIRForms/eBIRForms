driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1182 — BIR Form 0619F print preview on the native canvas — macOS proof

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `40216bad05ff502e910f034c14e2e0127e74fd14` (native Canvas preview)

## Semantic-input cleanup

The macOS web-sheet variant recipe and the suite's `macos` variant key are removed. The BEFORE pictures and 100% pairs for the scrolled regions captured through fixed-point input are removed too; the consolidated BEFORE report from that run is not kept.

The lower regions' web-sheet captures are not taken on macOS: `p1-bottom`. The remaining proof uses no fixed-point input.

The AFTER canvas lane never used the macOS web-sheet variant files or fixed-point input. Every `after-*` picture is therefore kept, including the lower-region canvas captures.

## Pairs kept

- `pair-fit.png`
- `pair-100-p1-top.png`

run date (Manila): 2026-12-12
