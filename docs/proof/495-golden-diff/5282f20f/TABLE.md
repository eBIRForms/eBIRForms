# #495 overflow-golden diff: b983b2a4 and 6fa1098d → 5282f20f

Probe: the repository’s ignored `write_overflow_probe_documents` test, with `OVERFLOW_PROBE_SHEETS` set to all 43 overflow-golden slugs and `OVERFLOW_PROBE_OUT` pointed at each raw dump directory. Every sheet is the concatenation of the probe’s 200-, 90- and 12-character fills, with tags one per line and embedded fonts/images omitted.

Revisions:

- `base-b983b2a4/`: main immediately before #495, `b983b2a4eff06b0c6203fd5829d62f5128db8639`.
- `pretick-6fa1098d/`: #495 immediately before the strip-tick fix, `6fa1098da05e478bc025c7c24f19b8793a60c925`.
- `head/`: #495 head `5282f20fab7aad8e90d44ddceeefb2f72762921e`. The intervening `bc679fab001f0511c6a7bd1367e5d8f5adf070fd`→`5282f20fab7aad8e90d44ddceeefb2f72762921e` commit changes only the strip-edges test and stale proof folders; the 43 probe outputs at the two revisions are byte-identical (verified by SHA-256 before labeling this dump at the newer head).

Diffs: `diffs/main/<sheet>.diff` is `diff -U0` from base to head; `diffs/pretick/<sheet>.diff` is `diff -U0` from pre-tick to head.

Golden count independently re-derived: `overflow-goldens.json` has 43 sheets and 43/43 hashes changed (`git diff --stat` reports 43 insertions and 43 deletions in that file).

Coverage: every diff line in both directions was classified. No line remains unexplained. Counts of truncation cuts count each probe input instance across the three concatenated fills. The continuation index lines, additional-sheet renumbering, closing-tag moves and top-only moves of labels/cells/rules are not independent content changes: they are the continuation list and elastic rows updating when a strip is removed, re-sized or re-drawn. They are included in the classification but not mistaken for new printed text. Strip heights below are the printed strip including its 1 pt rule, so the owner’s one-line change appears as 14→12 pt.

| sheet | truncation cuts moved to a word boundary, base→head | strips, base→head | strip drawing, base→head | other, base→head | pre-tick→head |
|---|---:|---|---|---|---|
| `0605-1999` | 30 | — | — | — | unchanged |
| `0619e-2018` | 30 | — | — | — | unchanged |
| `0619f-2018` | 30 | — | — | — | unchanged |
| `1600-pt-2018` | 37 | — | — | — | unchanged |
| `1600-vt-2018` | 49 | — | — | — | unchanged |
| `1600wp-2010` | 67 | — | — | — | unchanged |
| `1601-fq-2020` | 77 | — | — | — | unchanged |
| `1601c-2018` | 34 | `p1c223` right 593.7→595.2; `p1c225` right 593.7→595.2<br>`p1c223` 20→23 pt (200 fill); `p1c223` 14→12 pt (90 fill); `p1c225` 14→12 pt (90 fill)<br>none added; `p1c225` removed in 200 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×4; strip text rebased ×3; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1601eq-2019` | 35 | — | — | — | unchanged |
| `1602q-2019` | 24 | — | — | — | unchanged |
| `1603q-2018` | 18 | `p1c181` right 593.7→595.2<br>`p1c181` 20→34 pt (200 fill); `p1c181` 14→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×2; strip text rebased ×2; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1604c-2018` | 161 | — | — | — | unchanged |
| `1604e-2018` | 146 | — | — | — | unchanged |
| `1604f-2018` | 37 | — | — | — | unchanged |
| `1606-2018` | 38 | `p2c129` right 593.34→594.84<br>`p2c129` 20→23 pt (200 fill); `p2c129` 14→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×2; strip text rebased ×2; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1700-2018` | 85 | `p2c151` right 596.34→597.84; `p2c153` right 596.34→597.84; `p2c155` right 596.34→597.84; `p2c157` right 596.34→597.84<br>`p2c151` 20→34 pt (200 fill); `p2c153` 20→34 pt (200 fill); `p2c155` 20→23 pt (200 fill); `p2c151` 14→23 pt (90 fill); `p2c153` 14→12 pt (90 fill); `p2c155` 14→12 pt (90 fill); `p2c157` 14→12 pt (90 fill)<br>none added; `p2c157` removed in 200 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×8; strip text rebased ×7; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1701-2018` | 106 | `p2c134` right 598.14→599.64; `p3c16` right 598.14→599.64; `p4c213` right 324.28→600.6<br>`p2c134` 20→12 pt (200 fill); `p3c16` 20→12 pt (200 fill); `p4c213` 20→34 pt (200 fill); `p2c134` 14→12 pt (90 fill); `p3c16` 14→12 pt (90 fill); `p4c213` 20→23 pt (90 fill)<br>none added; `p2c139` removed in 200 fill/90 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×8; strip text rebased ×6; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1701a-2018` | 49 | `p2c29` right 597.66→599.16; `p2c34` right 597.66→599.16; `p2c176` right 597.66→599.16; `p2c62` right 597.66→599.16; `p2c67` right 597.66→599.16<br>`p2c29` 20→34 pt (200 fill); `p2c34` 20→34 pt (200 fill); `p2c176` 14→12 pt (90 fill); `p2c29` 14→12 pt (90 fill); `p2c34` 14→12 pt (90 fill); `p2c62` 14→12 pt (90 fill); `p2c67` 14→12 pt (90 fill)<br>none added; `p2c176` removed in 200 fill; `p2c62` removed in 200 fill; `p2c67` removed in 200 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×10; strip text rebased ×7; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1701ms-2024` | 261 | `p2c177` right 598.3→599.8; `p2c179` right 324.3→599.03<br>`p2c177` 20→45 pt (200 fill); `p2c179` 20→33.75 pt (200 fill); `p2c177` 14→23 pt (90 fill); `p2c179` 20→22.75 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×4; strip text rebased ×4; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1701q-2018` | 19 | `p2c148` right 596.22→597.72; `p2c150` right 596.22→597.72; `p2c152` right 596.22→597.72<br>`p2c148` 20→34 pt (200 fill); `p2c150` 20→34 pt (200 fill); `p2c152` 20→34 pt (200 fill); `p2c148` 14→12 pt (90 fill); `p2c150` 14→12 pt (90 fill); `p2c152` 14→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×6; strip text rebased ×6; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1702ex-2018` | 105 | — | — | — | unchanged |
| `1702mx-2018c` | 755 | `p2c278` right 593.46→594.96<br>`p2c278` 20→23 pt (200 fill); `p2c278` 14→23 pt (90 fill)<br>none added; `p2c280` removed in 200 fill/90 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×4; strip text rebased ×1; continuation index/elastic row positions updated with the strips; one bottom-row label/blank reseat in the same reflow | comb ticks removed; only amount-column edge verticals redrawn |
| `1702q-2018` | 124 | — | — | — | unchanged |
| `1702rt-2018c` | 55 | — | — | — | unchanged |
| `1706-2018` | 45 | `p2c150` right 591.54→593.04<br>`p2c150` 20→34 pt (200 fill); `p2c150` 14→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×2; strip text rebased ×2; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `1707-2021` | 31 | — | — | — | unchanged |
| `1707a-2021` | 75 | — | — | — | unchanged |
| `1800-2018` | 155 | — | — | — | unchanged |
| `1801-2018` | 228 | — | — | — | unchanged |
| `2000-dst-2018` | 44 | — | — | — | unchanged |
| `2000-ot-2018` | 136 | `p2c99` right 414.77→587.26<br>`p2c99` 20→23 pt (200 fill); `p2c99` 20→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×2; strip text rebased ×2; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `2200a-2020` | 447 | — | — | — | unchanged |
| `2200an-2018` | 311 | — | — | — | unchanged |
| `2200c-2018` | 253 | — | — | — | unchanged |
| `2200m-2018` | 178 | — | — | — | unchanged |
| `2200p-2020` | 420 | — | — | — | unchanged |
| `2200s-2018` | 79 | — | — | — | unchanged |
| `2200t-2020` | 424 | — | — | — | unchanged |
| `2550m-2007` | 448 | — | — | — | unchanged |
| `2550q-2024` | 57 | `p1c205` right 591.5→593; `p2c246` right 589.1→590.6; `p2c248` right 589.1→590.6; `p2c250` right 589.1→590.6<br>`p1c205` 20→34 pt (200 fill); `p2c246` 20→34 pt (200 fill); `p2c248` 20→45 pt (200 fill); `p1c205` 14→12 pt (90 fill); `p2c246` 14→12 pt (90 fill); `p2c248` 14→45 pt (90 fill); `p2c250` 14→12 pt (90 fill)<br>none added; `p2c250` removed in 200 fill | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×8; strip text rebased ×7; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `2551q-2018` | 13 | `p1c187` right 589.36→590.86<br>`p1c187` 20→34 pt (200 fill); `p1c187` 14→12 pt (90 fill)<br>none added; none removed | white row + continuous grey amount columns + frame/amount-edge rules | sheet field refilled ×2; strip text rebased ×2; continuation index/elastic row positions updated with the strips | comb ticks removed; only amount-column edge verticals redrawn |
| `2552-2018` | 214 | — | — | — | unchanged |
| `2553-1999` | 54 | — | — | — | unchanged |

## Classification notes

- **Truncation cuts:** both sides end in `...`, the writer value is unchanged, and the new displayed prefix ends at a word boundary after whitespace is normalized. These are the dominant change on sheets with no Rule 6 strip.
- **Sheet field refilled / strip text rebased:** on strips, the owning printed input is no longer blanked while the band carries the overflow; it keeps the first part, and its fitted font size changes with that shorter in-cell text. Correspondingly, the strip’s own input text starts after the retained prefix instead of repeating the whole writer value, and multi-line strips use per-line input boxes. These are the named “other” semantic changes and are counted per probe input instance.
- **Strip edges/heights/additions/removals:** read from the `data-rule6-band` containers, not inferred from individual SVG ticks. There were no added strips in base→head. All pre-tick band containers are byte-for-byte identical in geometry at head.
- **Strip drawing:** base already drew a white backing and frame; head keeps that white text row but adds continuous grey amount columns and black frame/amount-column edge rules over the sheet line work. Pre-tick→head changes only SVG `<rect>` lines: the comb ticks inside the grey amount columns are removed, while the amount-column divider/right-edge verticals are redrawn.
- **Explained fallout:** the thousands of top-only label/cell/rule moves on strip sheets are elastic rows reseating after the strip height or line count changes. Continuation-table rows, taxpayer headers, additional-sheet numbering and closing tags change only where the entries/overflow pages they describe change. They carry no independent edit.
- **Residual other:** none. The single `1702mx-2018c` container mismatch in the line diff is the bottom-row label/blank reseat caused by the strip reflow, not a horizontal/content change.
