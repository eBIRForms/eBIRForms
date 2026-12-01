# Per-form rounding audit for #814

Oracle: `mshta-rounding.md`. `toFixed` means the proven mshta rule: shortest round-trip decimal text, magnitude rounded half up. `formatCurrency`/`round()` means the official shared helper in `js/string-util.js` or `string-util2014.js`, whose money rule is `Math.floor(abs(x) * 100 + 0.50000000001) / 100` with the sign restored. These are different rules. `Math.round` is left as `Math.round`; it is not replaced by `toFixed`.

Method of audit: every active HTA named in `document-modes.md` was scanned for `.toFixed`, `Math.round`, `round()`, `formatCurrency`, `amtFormat`, `preciseCompute` and the round-down helpers. Incidental uses that only initialize a zero, format a rate, or normalize a typed input are identified as input-only. The Rust column names the numeric helper used on the corresponding computation path. “Fixed” means this branch changes the port; “match” means the existing port already implements the official method or the direct `.toFixed` call is inert/input-only.

| form | official money rounding on computation paths | Rust port | verdict |
|---|---|---|---|
| `0605-v2003` | `round()`/`formatCurrency` for entry arithmetic; serialized money is a `toFixed(2)`-style two-decimal rendering | `official_amount` entries; `form_0605_xml::format_money` now delegates to `to_fixed_text` | **fixed** |
| `0619e-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `0619f-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1600pt-v2018` | nested `.toFixed(2)` in Schedule 1 and Part II computations | shared `to_fixed_2` | **fixed** |
| `1600vt-v2018` | nested `.toFixed(2)` in Schedule 1 and Part II computations | shared `to_fixed_2` | **fixed** |
| `1600wp-v2010` | nested `.toFixed(2)` in the ATC amount/rate and total chain | shared `to_fixed_2` | **fixed** |
| `1601c-v2018` | nested `.toFixed(2)` throughout the Part II/Schedule 1 chain | was `(x * 100).round() / 100`; now shared `to_fixed_2` | **fixed** |
| `1601eq-v2018` | `round()`/`formatCurrency`; `.toFixed` is zero/input/rate formatting | `official_amount` chain | match |
| `1601fq-v2018` | `round()`/`formatCurrency`; `.toFixed` is zero/input/rate formatting | `official_amount` chain | match |
| `1602q-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1603q-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1604c-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1604e-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1604f-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `1606-v2018` | the four FMV `.toFixed(2)` temporaries are unused; money is `formatCurrency` | `official_amount`/shared cents chain | match |
| `1700-v2013` | entries use `round(this,2)`; computed items use `.toFixed(0)` whole pesos | entries use `official_amount`; private exact-binary `fixed0` replaced by shared `to_fixed_number(..., 0)` | **fixed** |
| `1701-v2018` | ordinary sums use `Math.round`; `calcTaxAmt` finishes with `.toFixed(0)` | `js_round` for sums; tax-table result now uses shared `to_fixed_number(..., 0)` | **fixed** |
| `1701a-v2018` | entries use `round(this,2)`; computed items use `.toFixed(0)` whole pesos | entries use `official_amount`; private exact-binary `fixed0` replaced by shared `to_fixed_number(..., 0)` | **fixed** |
| `1701ms-v2024` | `Math.round` and the form's whole-peso format helpers | `js_round` plus whole-peso formatting | match |
| `1701q-v2018` | nested `.toFixed(2)` in the derived-item chain; typed amounts use `round(this,2)` | private exact-binary copy replaced by shared `to_fixed_2`; typed amounts use `official_amount` | **fixed** |
| `1702ex-v2018c` | entries use `round(this)`; computed schedules use `.toFixed(0)` whole pesos | entries use `official_amount`; private exact-binary `fixed0` replaced by shared `to_fixed_number(..., 0)` | **fixed** |
| `1702mx-v2018c` | money inputs are normalized with `Math.round`; `.toFixed(0)` appears as a whole-peso normalization of values already constrained to whole pesos; percentage fields use `.toFixed` but are not money | signed integer whole-peso arithmetic; penalty whole-peso conversion remains `Math.round` semantics | match |
| `1702q-v2018c` | Schedule 1 uses `Math.round`; Schedules 2/3/4 and Part II have explicit `.toFixed(2)` or `.toFixed(5)` stages | `Math.round` stays `js_round`; the direct fixed stages now use shared `to_fixed_2`/`to_fixed_number` instead of the custom cent helper or no rounding | **fixed** |
| `1702rt-v2018c` | money inputs are normalized with `Math.round`; products use `getProduct2`/`Math.round`; `.toFixed` is percentage-input normalization, not money | signed integer whole-peso arithmetic and `Math.round` product helpers | match |
| `1706-v2018` | the four FMV `.toFixed(2)` temporaries are unused; money is `round()`/`formatCurrency` | shared event-form cents chain; existing direct fixed paths use `to_fixed_2` | match |
| `1707-v2021` | schedule totals and tax multiplications use explicit `.toFixed(2)`; share counts use `.toFixed(3)` | shared `to_fixed_text`/`format_fixed` paths | match |
| `1707a-v2021` | `Math.round` and `preciseCompute` (`Math.round(x * 100) / 100`) | `js_round` and the exact `precise` port | match |
| `1800-v2018` | `round()`/`formatCurrency`; `.toFixed` is input/zero formatting | shared event-form cents chain | match |
| `1801-v2018` | page-local `formatCurrency` is `toFixed(2)` plus grouping; other entries use `round()` | existing shared `to_fixed` port plus cents chain | match |
| `2000-v2018` | row and total tax bases use explicit `.toFixed(2)` | shared `to_fixed_2` through `fixed_cents` | **fixed** |
| `2000ot-v2018` | tax-base and Part II computations use explicit `.toFixed(2)`; DO122 block count uses `Math.round` | shared `fixed_cents`; the DO122 `.round()` remains `Math.round` semantics | match |
| `2200a-v2020` | row tax and `amtFormat` Part III chain are `toFixed(2)` | row tax already used `to_fixed_2`; Part III/schedule totals now use `to_fixed_2` instead of the custom cent helper | **fixed** |
| `2200an-v2018` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |
| `2200c-v2018` | every computed amount is `formatCurrency(x.toFixed(0))` | private exact-binary helper replaced by shared `to_fixed_number(..., 0)` | **fixed** |
| `2200m-v2018` | Schedule 1 total and Part III chain use explicit `.toFixed(2)` | computed totals/Part III now use shared `to_fixed_2`; typed inputs keep the custom `round()`/`formatCurrency` port | **fixed** |
| `2200p-v2020` | Schedule 1 total and Part III chain use explicit `.toFixed(2)` | computed totals/Part III now use shared `to_fixed_2`; typed inputs keep the custom `round()`/`formatCurrency` port | **fixed** |
| `2200s-v2018` | money is truncated by `roundDownComputation`/`roundDownWithAlert`, not rounded by `toFixed` | existing truncation port | match |
| `2200t-v2020` | `amtFormat` Part III chain is `toFixed(2)` | computed totals/Part III now use shared `to_fixed_2`; typed inputs keep the custom `round()`/`formatCurrency` port | **fixed** |
| `2550m-v2007` | most money uses `round()`/`formatCurrency`; Schedule 3B's balance has a nested `.toFixed(2)` | shared custom cents chain; Schedule 3B row balance now uses `to_fixed_2` | **fixed** |
| `2550q-v2024` | computed money uses `round()`/`formatCurrency`; direct `.toFixed` is input/popup normalization | internal exact cent rounding replaced by the existing official `formatCurrency` cent port | **fixed** |
| `2551q-v2018` | ATC and Part II computations use `formatCurrency`; inputs use `round(this,2)` | internal `(x * 100).round() / 100` replaced by the official `formatCurrency` cent port | **fixed** |
| `2552-v2018` | computed amounts are `formatCurrency((x).toFixed(0))` whole pesos | exact `.round()` replaced by shared `to_fixed_number(..., 0)` | **fixed** |
| `2553-v1999` | `round()`/`formatCurrency`; `.toFixed` is input-only | `official_amount` chain | match |

## Remaining distinction deliberately preserved

`Math.round(x * 100) / 100` is not the proven `toFixed(2)` rule. It remains only where the official script actually uses it, principally 1707A `preciseCompute` and statutory/block-count calculations such as 2000OT DO122. The custom `round()`/`formatCurrency` epsilon rule also remains where the official script uses those helpers; it is not rewritten as `toFixed`.
