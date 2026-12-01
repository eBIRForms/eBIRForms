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
| `1706-v2018` | `blockletter` normalizes the four typed FMV inputs with `parseFloat(...).toFixed(2)`, then `round(this,2)` runs | shared event-form cents chain with `to_fixed_2` input normalization | match |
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

## Review follow-up quotes: decisive official lines

These are the exact official-source lines deciding the follow-up review. The shared `round(number,2)`/`formatCurrency(number)` implementation is in `package/js/string-util.js`: line 307 is `num = Math.floor(num * 100 + 0.50000000001);`, line 346 is the same rule in `formatCurrency`, and line 354 returns the sign-adjusted cents text. Both helpers therefore round cent magnitudes half away from zero with the official epsilon.

### 1702Q Schedule 2 Item 11

`BIR-Form1702Qv2018C.hta`, `Sched2_Computation`, lines 9294-9295:

```js
var ComputeSched2_11 = formatCurrency((NumWithComma(d.getElementById("frm1702q:Sched2:txtTax9").value) * NumWithComma(d.getElementById("frm1702q:Sched2:txtTax10").value) * 1 / 100).toFixed(5));
d.getElementById('frm1702q:Sched2:txtTax11').value = formatCurrency(Math.round(NumWithComma(ComputeSched2_11).toFixed(2).toString()));
```

The port is exactly this chain: proven `toFixed(5)`, official `formatCurrency`, proven `toFixed(2)`, then JavaScript `Math.round`. For taxable income `99` and typed rate `0.5`, the raw product is `0.495`; `toFixed(5)` writes `0.49500`, official `formatCurrency` writes `0.50` because line 346 adds `0.50000000001`, and the final `Math.round` therefore receives `0.50` and yields `1`. The exact official chain contradicts the review's expected `0`; the unit test asserts the official-chain result `1`.

### 1706 typed FMV inputs

`BIR-Form1706.hta` lines 1211, 1215, 1221 and 1225 bind `txtFMVLand`, `txtFMVZonal`, `txtFMVImprovements` and `txtFMVBIR` to:

```html
onblur="blockletter(this);tickCheckboxWithValue(this);round(this,2);computeFMVLI()"
```

`blockletter` at lines 3922-3932 is decisive:

```js
var number = parseFloat(e.value).toFixed(2);
...
e.value = '' + number;
```

Thus typed FMV values really do pass through legacy `toFixed(2)` before `round(this,2)` and `computeFMVLI`. Typed `1234567.005` is `.01`, not `.00`; the Rust `cents(to_fixed_2(v))` normalization and the three 1706 golden moves stay.

### 2550Q computed output VAT

`BIR-Form2550Qv2024.hta`, `compute31AB`, lines 7187-7188:

```js
d.getElementById('frm2550qv2024:outputVatSales').value = formatCurrency(NumWithComma(d.getElementById('frm2550qv2024:vatableSales').value) * 0.12);
d.getElementById('frm2550qv2024:outputTaxDue').value = formatCurrency(NumWithComma(d.getElementById('frm2550qv2024:vatableSales').value) * 0.12);
```

There is no `.toFixed(2)` in this computed-money chain. The Rust `money()` helper matches the quoted `formatCurrency` behavior. The rules JSON now says the same and distinguishes the popup input-normalization `.toFixed(2)` calls from these computed totals.

### 2550M Schedule 3B balance

`BIR-Form2550M.hta`, `computeSumTax3B`, line 6602:

```js
d.getElementById('txtBalInputTax3B' + i).value = formatCurrency((NumWithComma(d.getElementById('txtBalInputTaxPrevious3B' + i).value) - NumWithComma(d.getElementById('txtAllowInputTax3B' + i).value) ).toFixed(2));
```

The added `to_fixed_2` stays because the official subtraction is explicitly `.toFixed(2)` before `formatCurrency`.

### 1600WP schedule withholding

`BIR-Form1600WP.hta`, `computeDtShedTaxWithheld`, lines 3522-3524:

```js
d.getElementById('frm1600WP:dtSched:taxWithheld'+i).value = formatCurrency((NumWithComma( d.getElementById('frm1600WP:dtSched:amount'+i).value) * ( d.getElementById('frm1600WP:dtSched:txtRatePercent'+i).value / 100 ).toFixed(2) ).toFixed(2));
var taxwithheld = parseFloat(NumWithComma(d.getElementById('frm1600WP:dtSched:taxWithheld'+i).value)*1).toFixed(2) ;
totalsum = (totalsum*1 + taxwithheld*1).toFixed(2);
```

The shared-helper replacement is justified: the rate fraction, row product, parsed row amount and running total are all explicit official `.toFixed(2)` stages.

### 1601C penalty inputs and totals

`BIR-Form1601Cv2018.hta` line 921 binds Item 32 and line 941 binds Item 33 to:

```html
onblur="round(this,2);computePenalties()"
```

`computePenalties` line 3543 and `computeTaxAmountStillDue` line 3568 are explicit total chains:

```js
var tax35 = formatCurrency((NumWithComma(d.getElementById("frm1601c:txtTax32").value)*1 + NumWithComma(d.getElementById("frm1601c:txtTax33").value)*1 + NumWithComma(d.getElementById("frm1601c:txtTax34").value)*1).toFixed(2));
var tax36 = formatCurrency((NumWithComma(d.getElementById("frm1601c:txtTax31").value)*1 + NumWithComma(d.getElementById("frm1601c:txtTax35").value)*1).toFixed(2));
```

The new unit test covers a typed positive half-cent and the rounded penalty-total chain with these official lines quoted beside it.

### 2551Q negative half-cent

The 2551Q inputs use the same shared `round(this,2)` helper. Its decisive official line is `package/js/string-util.js` line 307, `num = Math.floor(num * 100 + 0.50000000001);`, with the sign restored in the returned text. The mshta oracle separately proves negative half-away `toFixed` lines `-0.125 -> -0.13` and `-1.005 -> -1.01`; the new 2551Q unit test asserts `round_to_cents(-0.005) == -0.01`.
