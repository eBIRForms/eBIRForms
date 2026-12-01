# Document modes in the official eBIRForms package

Source: `hexuria/buwiz-validation` `package/forms/*.hta`, matched by `tools/official-xml/forms.txt`. An HTA with no `X-UA-Compatible` meta runs mshta in its legacy document mode; the one `IE=edge` form runs the edge engine. `IE=EmulateIE8` is reported separately because it is neither absence nor edge.

| form | official HTA | X-UA meta | mode | Rust rounding helper |
|---|---|---|---|---|
| `0605-v2003` | `BIR-Form0605.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `0619e-v2018` | `BIR-Form0619E.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `0619f-v2018` | `BIR-Form0619F.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1600pt-v2018` | `BIR-Form1600PTv2018.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1600vt-v2018` | `BIR-Form1600VTv2018.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1600wp-v2010` | `BIR-Form1600WP.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1601c-v2018` | `BIR-Form1601Cv2018.hta` | no | legacy (no meta) | shared proven `to_fixed_2` for the direct `.toFixed(2)` chain |
| `1601eq-v2018` | `BIR-Form1601EQ.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1601fq-v2018` | `BIR-Form1601FQ.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1602q-v2018` | `BIR-Form1602Qv2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1603q-v2018` | `BIR-Form1603Qv2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1604c-v2018` | `BIR-Form1604C.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1604e-v2018` | `BIR-Form1604Ev2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1604f-v2018` | `BIR-Form1604F.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1606-v2018` | `BIR-Form1606.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1700-v2013` | `BIR-Form1700v2018.hta` | no | legacy (no meta) | delegated to the shared proven mshta `to_fixed_number(..., 0)` helper |
| `1701-v2018` | `BIR-Form1701v2018.hta` | no | legacy (no meta) | `Math.round` sums stay as `js_round`; `calcTaxAmt` + `toFixed(0)` delegates to the shared proven helper |
| `1701a-v2018` | `BIR-Form1701A.hta` | no | legacy (no meta) | delegated to the shared proven mshta `to_fixed_number(..., 0)` helper |
| `1701ms-v2024` | `BIR-Form1701MS.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1701q-v2018` | `BIR-Form1701Qv2018.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1702ex-v2018c` | `BIR-Form1702EXv2018C.hta` | no | legacy (no meta) | delegated to the shared proven mshta `to_fixed_number(..., 0)` helper |
| `1702mx-v2018c` | `BIR-Form1702MXv2018C.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1702q-v2018c` | `BIR-Form1702Qv2018C.hta` | no | legacy (no meta) | `Math.round` as `js_round`; shared proven `to_fixed_2`/`to_fixed_number` for the direct fixed stages |
| `1702rt-v2018c` | `BIR-Form1702RTv2018C.hta` | yes | IE=edge | whole-peso/`Math.round` port; not the legacy `toFixed` helper |
| `1706-v2018` | `BIR-Form1706.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1707-v2021` | `BIR-Form1707v2021.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `1707a-v2021` | `BIR-Form1707Av2021.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1800-v2018` | `BIR-Form1800v2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `1801-v2018` | `BIR-Form1801v2018.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `2000-v2018` | `BIR-Form2000v2018.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `2000ot-v2018` | `BIR-Form2000OTv2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `2200a-v2020` | `BIR-Form2200Av2020.hta` | no | legacy (no meta) | shared legacy `to_fixed_text`/`to_fixed_2` |
| `2200an-v2018` | `BIR-Form2200ANv2018.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `2200c-v2018` | `BIR-Form2200Cv2018.hta` | no | legacy (no meta) | delegated to the shared proven mshta `to_fixed_number(..., 0)` helper |
| `2200m-v2018` | `BIR-Form2200Mv2018.hta` | no | legacy (no meta) | typed inputs use official `round()`/format helper chain; computed totals use shared proven `to_fixed_2` |
| `2200p-v2020` | `BIR-Form2200Pv2020.hta` | no | legacy (no meta) | typed inputs use official `round()`/format helper chain; computed totals use shared proven `to_fixed_2` |
| `2200s-v2018` | `BIR-Form2200S.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
| `2200t-v2020` | `BIR-Form2200Tv2020.hta` | no | legacy (no meta) | typed inputs use official `round()`/format helper chain; computed totals use shared proven `to_fixed_2` |
| `2550m-v2007` | `BIR-Form2550M.hta` | no | legacy (no meta) | official `round()`/format helper chain; Schedule 3B balance uses shared proven `to_fixed_2` |
| `2550q-v2024` | `BIR-Form2550Qv2024.hta` | yes | IE=EmulateIE8 | official `formatCurrency` epsilon-cent port; no private exact cent rounder remains |
| `2551q-v2018` | `BIR-Form2551Qv2018.hta` | no | legacy (no meta) | official `round()`/`formatCurrency` epsilon-cent port; no private exact cent rounder remains |
| `2552-v2018` | `BIR-Form2552v2018.hta` | no | legacy (no meta) | delegated to the shared proven mshta `to_fixed_number(..., 0)` helper |
| `2553-v1999` | `BIR-Form2553.hta` | no | legacy (no meta) | official `round()`/format helper chain; no private exact-binary `toFixed` copy found |
