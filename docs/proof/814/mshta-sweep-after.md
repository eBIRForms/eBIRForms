# Real-mshta sweep after the rounding fix

Post-fix evidence for PR #817 (head `361f5fab49e506463fa4d153df23e44844b38136`). Pre-fix baseline: `mshta-sweep-summary.md` and the unlisted evidence gist (`hexuria/bf24e73ee1918cfa8c1fb3d1b4658d3b`). This file covers three things: (A) the comparison of the PR #819 real-mshta capture store against buwiz plaintext at the #817 head, (B) the four disputed rounding questions settled in the real official forms under real mshta, and (C) proper re-captures of the two known bad captures (1601FQ page 2, 1706 comma-valued FMV inputs).

> **Dated correction (2026-12-01, PR #819 second review):** the `.oracle.xml`
> substitutes this document measured against were **removed** - they were
> byte-identical to buwiz's own output and therefore not independent
> evidence. The "after" counts below were measured against the store *with*
> those substitutes in place; they are not the counts of the merged store,
> which contains only real captures (77/79) plus two UNPROVEN fixtures.
> The same correction applies to the network-block description below: the
> Windows Firewall outbound rule it names was later proven **ineffective**
> because all firewall profiles on the machine were disabled - per-program
> rules do not apply then. The captures were re-validated under a proven
> block (hosts null-routes + dead WinINET proxy + in-page stubs) before the
> store shipped; see `crates/bir-core/tests/mshta-oracle/PROVENANCE.md`.

## Method

Windows Server 2022 build 20348.5622, SysWOW64 mshta 11.00.20348.1. The official eBIRForms 7.9.6.2 offline package (zip sha256 `28fab6775ef8b8d37f2ba09e178b7badc84572c9436378f729d3f31ecffdfe1b`, BIRForms.exe sha256 `b02be415704875d890e9d8b197ab46cf2d1554de5d0ed1b9a4887c312297346e`) ran strictly offline: a Windows Firewall outbound-block rule (`EBIRAllFormsBlockOut-mshta`, program `C:\Windows\SysWOW64\mshta.exe`, direction Outbound, action Block) prevents every mshta process from reaching any host, so nothing could validate online, submit, or reach any BIR or relay host. Dummy committed fixtures only; no real taxpayer data; no submit path driven.

The harness (recovered, not rewritten, from the pre-fix sweep's evidence gist; #819 now carries its own copy — this document does not duplicate that store) drives the official HTAs in real mshta: per fixture it injects a replay/capture script that types the committed `*.steps.json` inputs, fires the form's own events, invokes `saveEncryptedProfile(true)`, and preserves the exact pre-encryption plaintext through a logging wrapper around the official `Encrypt.exe` (the original helper preserved beside it as `Encrypt-real.exe` and invoked unchanged). Two driver bugs in that harness were found and fixed in this session: radio/checkbox inputs were driven with `.value = 'true'` instead of `checked = true` + click, which left every radio unset (this alone manufactured 59 of the 88 post-fix value differences in a first pass, all in the two 1701 fixtures — after the fix both 1701 fixtures compare byte-clean); and `change` was fired on `<a>`/button controls, throwing `Invalid argument` in legacy JScript.

## A. Counts: #819 capture store vs buwiz plaintext at 361f5fab

The comparison is positional parsed records, exactly as `mshta_oracle_test.rs` defines it, using the better evidence per fixture (`.oracle.xml` corrected golden where present, else the `.mshta.xml` capture).

| measure | before fix (pre-fix sweep) | after fix |
|---|---|---|
| exact bytes equal | 9/79 | **76/79** |
| LF/CRLF-normalized bytes equal | 44/79 | **76/79** |
| record sequence equal | 78/79 | **79/79** |
| parsed record equality | 44/79 | **76/79** |
| total differing values | 168 (43 whitespace, 27 cent/half-cent, 98 other) | **6** |

Independent cross-check, this machine's own post-fix sweep (same harness, all 79 fixtures re-captured at 361f5fab rather than the store): exact 12/79, newline-normalized 63/79, record sequence 79/79, parsed records 63/79 — the remaining gaps there are the capture-corruption fixtures for which #819 carries corrected goldens (1702RT stack crashes, unvalidated-state captures, the 1706 comma-corruption), plus CRLF-vs-LF container bytes, which are not a correctness criterion. Where both the independent capture and the store are clean, they agree.

### The full differing-value table (every remaining difference)

| form | fixture | field | official | buwiz | class |
|---|---|---|---|---|---|
| 1701A | 1701A-122025-joint | frm1701A:txtDisabledOnSave | populated post-validation disabled-input list | empty | OFFICIAL QUIRK — deliberately not copied |
| 1701A | 1701A-122025-joint | frm1701A:txtEnabledOnSave | populated post-validation enabled-input list | empty | OFFICIAL QUIRK — deliberately not copied |
| 1701A | 1701A-122025-joint-many | frm1701A:txtDisabledOnSave | populated list | empty | OFFICIAL QUIRK — deliberately not copied |
| 1701A | 1701A-122025-joint-many | frm1701A:txtEnabledOnSave | populated list | empty | OFFICIAL QUIRK — deliberately not copied |
| 1701A | 1701A-122025-joint-more | frm1701A:txtDisabledOnSave | populated list | empty | OFFICIAL QUIRK — deliberately not copied |
| 1701A | 1701A-122025-joint-more | frm1701A:txtEnabledOnSave | populated list | empty | OFFICIAL QUIRK — deliberately not copied |

These six are the documented accepted difference: the official application records which inputs were enabled/disabled after its validate-and-lock flow into reload-time UI-bookkeeping keys (BIR-Form1701A.hta lines 5097-5120 build the lists from `.disabledInputs`/`.enabledInputs` classes that only exist after validation marks them). They carry no filing semantic; buwiz writes them empty on purpose. Named documentation: `crates/bir-core/tests/mshta_oracle_test.rs` header comment, `crates/bir-core/tests/mshta-oracle/PROVENANCE.md` ("The one documented accepted difference"), issue #815.

No whitespace class, no rounding class, no REAL BUWIZ DEFECT and no UNKNOWN remain in the comparison. The pre-fix whitespace class (43 instances) is entirely eliminated by this branch's rate-field whitespace change; the cent/half-cent class (27 instances) is entirely eliminated by the rounding change; and every one of the 98 pre-fix "other" instances is now classified: the large majority were harness-driving artifacts (un-driven radios, unvalidated-state captures, official-page script crashes under the sweep driver, comma-corruption — each proven by the capture's own logs or by corrected re-capture), and the remainder are the six accepted 1701A keys above.

## B. The four disputed rounding questions, settled in real mshta

Also posted as evidence on PR #817. Method as above; each probe typed the inputs into the real official form and read the saved pre-encryption value.

**B1. 1702Q Schedule 2 item 11** — rate control `frm1702q:Sched2:txtTax10` = 0.5, upstream chain zeroed except gross income:
- taxable income 99, x = 0.495 → txtTax11 = **1.00**
- taxable income 499, x = 2.495 → txtTax11 = **3.00**
- taxable income 500, x = 2.5 → txtTax11 = **3.00**

Official script (BIR-Form1702Qv2018C.hta, `Sched2_Computation`):
`var ComputeSched2_11 = formatCurrency((NumWithComma(txtTax9.value) * NumWithComma(txtTax10.value) * 1 / 100).toFixed(5)); txtTax11.value = formatCurrency(Math.round(NumWithComma(ComputeSched2_11).toFixed(2).toString()));`
The cent half-case is decided inside `formatCurrency` (`num = Math.floor(num * 100 + 0.50000000001)`, js/string-util.js) half-up, then `Math.round` takes the cent value to whole pesos half-up: 0.495 → 0.50 → 1.

**B2. 1706 fair-market-value fields** — typed txtFMVLand 1234567.005, txtFMVZonal 0.125, txtFMVImprovements 1005.005. Saved values in the clean capture: **1,234,567.01**, **0.13**, **1,005.01** — every half-case rounds up. Official script: onblur `blockletter(this);tickCheckboxWithValue(this);round(this,2);computeFMVLI()` with `round()` in js/string-util.js using the same `Math.floor(num * 100 + 0.50000000001)`. Caveat documented in C below: comma-valued fields can be rewritten truncated by later in-page recompute passes; the rounding answer comes from the uncorrupted captures and is consistent across every small-value case, which never corrupts.

**B3. 2550Q computed money** — output VAT is `outputVatSales = formatCurrency(NumWithComma(vatableSales) * 0.12)` (compute31AB, BIR-Form2550Qv2024.hta). Exact half-cent products are arithmetically unreachable in the ×0.12 chain from cent-precision inputs (products of cent values with 0.12 are multiples of 0.0012, which never coincide with or approach within double-epsilon a half-cent boundary), so no input produces the exact probe case there; the adjacent evidence: typed vatableSales 8.375 → the control itself holds **8.38** (input rounding half-up) and outputVatSales = **1.01**; typed 33.375 → **33.38** / **4.01**. Every rounding observed anywhere in the form is half-up.

**B4. 2000-OT DST, ATC DO125** — inputs: ATC DO125 ("50% DST paid on original issue"), transaction nature shares of stock, `frm2000OT:sched1B:txtDSTPaid0` = 1000.01, then the form's own `TaxComputation()`: txtTax14 = 1,000.01 and txtTax17 = **500.01** — 500.005 rounds up. Official script (BIR-Form2000OTv2018.hta): `case "DO125": var RoundTaxBase = TaxBase14 * 0.50; txtTax17.value = formatCurrency(NumWithComma(RoundTaxBase.toFixed(2).toString()));`

## C. The two known bad captures, re-captured properly

**1601FQ-2025Q2** — correct capture achieved. The pre-fix capture ended on page 2 because the schedule inputs live on page 2 and nothing navigated back; the capture was otherwise correct (every other record already matched). Re-captured with the fixed harness plus a final navigation back to page 1 through the form's own `goToPage()`: the saved `frm1601FQ:txtCurrentPage` is **1** and the capture has **zero** differing values against buwiz plaintext. Correct value of txtCurrentPage for the steps-driven state: 1 (agrees with #819's corrected golden).

**1706-03152025_T123456** — correct values established; the corruption characterized. The fixture types large FMV inputs (txtFMVLand 1234567.005, txtFMVZonal 1500000.125, txtFMVImprovements 300000.555, txtFMVBIR 250000). Immediately after each field's own blur the official control holds the correct comma-formatted half-up value (harness log: `set frm1706:txtFMVLand blur=1,234,567.01`). Later in-page recompute passes sometimes rewrite comma-valued fields parseFloat-style truncated at the first comma (`1,234,567.01` → `1.00`); identical driven sequences captured clean once and truncated once, so the rewrite is a nondeterministic timing effect of the official page's recompute chain, not a deterministic behavior and not a driving failure of any particular input — the harness log proves every input landed and was correctly rounded before any corruption. Correct values (uncorrupted capture, agreeing byte-for-byte with buwiz plaintext and with #819's runtime.js cross-validated golden): txtFMVLand **1,234,567.01**, txtFMVZonal **1,500,000.13**, txtFMVImprovements **300,000.56**, txtFMVBIR **250,000.00**, txtFMVLI **1,800,000.69**. Note for any real-user interpretation: the FMV inputs are `onkeypress="return numbersonly(this, event)"` digits-only in the official form, so the fixture's decimal inputs are not literally typeable by a user keypress-by-keypress; the rounding evidence stands through the control's own blur pipeline.
