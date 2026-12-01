# Rounding grep verdicts

Inventory of `rg -n '\{[^}]*:\.2\}|\.round\(\)|\* 100\.0' crates/bir-core/src/forms -g '*.rs'` after delegating the 1701Q and 0605 copies. Line numbers are for this branch and will drift; the verdict is the durable part.

| match | verdict |
|---|---|
| `crates/bir-core/src/forms/form_2550q.rs:1395` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2550q.rs:2010` | legacy-import identifier formatting only; not an official money computation |
| `crates/bir-core/src/forms/form_2550q.rs:2077` | documented official 2550Q formatCurrency formula; independent of legacy toFixed |
| `crates/bir-core/src/forms/form_2550q.rs:2231` | private exact-binary cent rounder used for nonnegative VAT totals; not a toFixed call site; negative half-cent semantics remain unproven |
| `crates/bir-core/src/forms/form_2552.rs:248` | whole-peso conversion of a computed penalty input; the cent formatting goes through official_amount, not a money-toFixed copy |
| `crates/bir-core/src/forms/form_1702ex.rs:368` | private exact-binary toFixed(0) copy in a legacy form; candidate for the shared helper after the mshta rule is fixed |
| `crates/bir-core/src/forms/form_2553.rs:411` | editable-rate display formatter; rates are constrained to cent precision, so no money-rounding decision |
| `crates/bir-core/src/forms/form_2550q_xml.rs:2159` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2550q_xml.rs:2166` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1702mx.rs:79` | whole-peso penalty conversion; not a two-decimal money formatter |
| `crates/bir-core/src/forms/form_0619f_xml.rs:584` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_0619f_xml.rs:717` | serializer formats an already cent-valued payment amount; no independent computation rounding |
| `crates/bir-core/src/forms/form_0619f_xml.rs:725` | serializer formats an already cent-valued optional amount; no independent computation rounding |
| `crates/bir-core/src/forms/form_0619f.rs:557` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2200a.rs:990` | row helper invocation; the row implementation uses the shared `official_amount`/`round()` formatter, not a private exact-binary toFixed copy |
| `crates/bir-core/src/forms/form_2200a.rs:996` | row helper invocation; the row implementation uses the shared `official_amount`/`round()` formatter, not a private exact-binary toFixed copy |
| `crates/bir-core/src/forms/official_inputs.rs:140` | shared tolerance probe, not output rounding |
| `crates/bir-core/src/forms/official_inputs.rs:141` | shared tolerance probe, not output rounding |
| `crates/bir-core/src/forms/official_inputs.rs:149` | shared integer-cent conversion after decimal text rounding, not output rounding |
| `crates/bir-core/src/forms/official_inputs.rs:235` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/queueable.rs:1236` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/queueable.rs:1240` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2000ot.rs:427` | official formula rounds the number of 1000-peso units before multiplying; not a toFixed money formatter |
| `crates/bir-core/src/forms/form_2000ot.rs:1024` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2200t.rs:832` | row helper invocation; the row implementation uses the shared `official_amount`/`round()` formatter, not a private exact-binary toFixed copy |
| `crates/bir-core/src/forms/form_2200t.rs:836` | row helper invocation; the row implementation uses the shared `official_amount`/`round()` formatter, not a private exact-binary toFixed copy |
| `crates/bir-core/src/forms/form_1702mx_xml.rs:1271` | percent validation scaling, not output rounding |
| `crates/bir-core/src/forms/form_1702mx_xml.rs:1272` | percent validation scaling, not output rounding |
| `crates/bir-core/src/forms/form_1702mx_xml.rs:1273` | percent validation scaling, not output rounding |
| `crates/bir-core/src/forms/form_1707a.rs:189` | explicit port of official preciseCompute = Math.round(x*100)/100; uses the JS-toward-plus-infinity js_round helper, so not a legacy-toFixed copy |
| `crates/bir-core/src/forms/form_0619e.rs:517` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2551q_xml.rs:671` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1601c.rs:87` | private exact-binary cent rounder for a nonnegative adjustment; not a toFixed call site; negative half-cent semantics remain unproven |
| `crates/bir-core/src/forms/form_1800.rs:1042` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1702rt.rs:117` | whole-peso penalty conversion; not a two-decimal money formatter |
| `crates/bir-core/src/forms/form_1700.rs:250` | private exact-binary toFixed(0) copy in a legacy form; candidate for the shared helper after the mshta rule is fixed |
| `crates/bir-core/src/forms/form_0605_xml.rs:747` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_1702q.rs:610` | print comb digit extraction for rates; not money rounding |
| `crates/bir-core/src/forms/form_1701q_xml.rs:1304` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_1701q_xml.rs:1417` | XML truncation serializer, deliberately floor-with-epsilon rather than toFixed; separate official behavior |
| `crates/bir-core/src/forms/form_2551q.rs:39` | input-comb width test formatting, not a stored money rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:54` | typed-input width formatting, not a stored money rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:102` | private exact-binary cent rounder for nonnegative percentage-tax amounts; not a toFixed call site; negative half-cent semantics remain unproven |
| `crates/bir-core/src/forms/form_2551q.rs:954` | sum of nonnegative tax-due amounts through the form-specific cent rounder |
| `crates/bir-core/src/forms/form_2551q.rs:983` | nonnegative tax payable/credit difference through the form-specific cent rounder; negative overpayment half-cent semantics remain unproven |
| `crates/bir-core/src/forms/form_2551q.rs:1084` | sum of nonnegative penalty amounts through the form-specific cent rounder |
| `crates/bir-core/src/forms/form_2551q.rs:1087` | nonnegative total amount through the form-specific cent rounder |
| `crates/bir-core/src/forms/form_2551q.rs:1595` | integer-cent snapshot conversion, not output rounding |
| `crates/bir-core/src/forms/form_2551q.rs:1669` | entry display formatting of already computed amounts; not an independent computation rounding |
| `crates/bir-core/src/forms/form_2551q.rs:2286` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:2297` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:2300` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:2313` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:2580` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:2614` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_2551q.rs:4265` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2551q.rs:4276` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2551q.rs:4316` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2551q.rs:4601` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_2551q.rs:5271` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1601c_xml.rs:757` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_1601c_xml.rs:920` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1701_xml.rs:1672` | serializer formats already computed payment amounts; no independent computation rounding |
| `crates/bir-core/src/forms/form_0619e_xml.rs:598` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_0619e_xml.rs:730` | serializer formats an already cent-valued payment amount; no independent computation rounding |
| `crates/bir-core/src/forms/form_0619e_xml.rs:738` | serializer formats an already cent-valued optional amount; no independent computation rounding |
| `crates/bir-core/src/forms/form_1701a.rs:318` | private exact-binary toFixed(0) copy in a legacy form; candidate for the shared helper after the mshta rule is fixed |
| `crates/bir-core/src/forms/form_1801.rs:1544` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/form_1701q_official.rs:581` | cent-precision validation probe after shared rounding, not output rounding |
| `crates/bir-core/src/forms/penalty_items.rs:164` | shared penalty storage rounding used across forms; official provenance is form-specific, not one of the missed legacy-toFixed copies |
| `crates/bir-core/src/forms/penalty_items.rs:165` | whole-peso penalty conversion; not a two-decimal money formatter |
| `crates/bir-core/src/forms/penalty_items.rs:664` | diagnostic text only; no rounding decision |
| `crates/bir-core/src/forms/form_1606.rs:895` | print comb digit extraction for a fixed one-decimal rate; not money rounding |
| `crates/bir-core/src/forms/agent/probe.rs:1370` | test expectation or test diagnostic only; no production behavior |
| `crates/bir-core/src/forms/agent/probe.rs:1371` | test expectation or test diagnostic only; no production behavior |

## Result

The two exact-binary legacy money-formatting copies named in review (1701Q and 0605) now delegate to `official_inputs::to_fixed_text`/`to_fixed_2`. The remaining production matches are diagnostics, validation probes, serializer rendering of already computed cent values, explicit official `Math.round`/`formatCurrency` formulas, whole-peso conversions, print-comb digit extraction, or form-specific cent rounders whose inputs are nonnegative in normal operation. Three legacy whole-peso `toFixed(0)` copies (`1700`, `1701A`, `1702EX`) are still private exact-binary implementations; they were not among the golden changes and are marked above as candidates for the shared helper once the Windows-mshta rounding rule is fixed. No verdict in this table is itself proof of the final legacy `toFixed` rule.
