# 1702-RT / 0605 / 1707 real-mshta oracle findings

Date: 2026-12-02. Machine: Windows Server 2022 build 20348.5622, SysWOW64 mshta
11.00.20348.1. Package: official Offline eBIRForms v7.9.6.2.1 (zip sha256
28fab6775ef8b8d37f2ba09e178b7badc84572c9436378f729d3f31ecffdfe1b), run offline
with BIR hosts null-routed and the WinINET proxy pointed at a dead local port,
proven by a failing probe before every capture batch. Fictitious data only;
nothing was submitted. Harness: the sweep harness kept on the capturing machine
(not committed; issue #832 tracks shipping a proven-safe driver).

## The "Out of stack space" / 1702-RT capture question (#89, #99, UNPROVEN fixtures)

Verdict: **a real user does not hit these errors; they are driver artifacts.**

Evidence gathered this session:

1. The pristine, unmodified `BIR-Form1702RTv2018C.hta` (IE=edge mode) loaded in
   real mshta renders completely with zero script-error dialogs (observed
   directly on the machine's display).
2. The harness-instrumented copy of the same form throws `Cannot assign to
   variable` continuously — hundreds of identical modal script-error dialogs,
   roughly one per driven step — starting at page initialization, before any
   fixture step runs (proven by a zero-step control: 21 dialogs in 75 seconds
   with an empty step list). Because the first error fires before the harness's
   logging initialises, no capture log is ever written and the batch times out.
3. The modal dialog blocks all execution until dismissed. The earlier "Out of
   stack space" attribution came from error text collected during partial runs;
   the gating failure is the init-time error storm, not user-visible behavior.
4. The #89 human verification is consistent with this: a person clicking
   through IE's script prompts completed all 179 steps with "Validation
   successful". The errors do not occur for real interactive use; they are
   induced by the harness's injected compatibility shims (prototype polyfills,
   `document.getElementById` wrapping, ActiveXObject/XHR network stubs)
   interacting with an IE=edge page, and by fixture step snippets authored as
   modern JavaScript (`document.getElementById.bind`,
   `Array.prototype.forEach.call`, bare undeclared-variable assignment) that
   legacy JScript cannot evaluate.

The two fixtures stay UNPROVEN with corrected reasons in
`crates/bir-core/tests/mshta_oracle_test.rs`: no real-mshta capture of the
driven path exists because the capture driver cannot yet run the steps without
throwing in the injected harness itself. Fixing that is driver work owned by
issue #832, not a forms-parity question — the official form itself is fine.

## #99: the "more rows" save differences, classified record by record

Comparison inputs: the real-mshta capture quoted in #99 vs buwiz plaintext at
main for `1702RT-122025-more`.

1. **CRLF vs LF line endings — expected container difference, not a content
   difference.** Real mshta writes CRLF; buwiz plaintext is LF. All comparisons
   normalise line endings first.
2. **Trailing `0` after the rights trailer — expected save-path difference.**
   Per hexuria's own analysis on the issue, the SFTP-upload/pre-encryption path
   (`saveEncryptedProfile(true)`) writes the trailer `BIR 2014.0` while the
   ordinary save writes `BIR 2014.` — artifact stages must not be compared
   across.
3. **`escape()`d values — same expected save-path difference** (the ordinary
   Save-button path escapes values; the submit/pre-encryption path does not).
4. **Part III item 23 Cash/Bank Debit Memo fields — harness/fixture artifact;
   the sample values are unreachable in the real program.** The inputs are
   disabled in the official markup itself (line 1027):

   `<input disabled ="disabled" id="frm1702RT:txtPg1Pt3I23DebitMemoC1" ...>`

   The same holds for `txtPg1Pt3I23DebitMemoC2`, `...C3Date`, `...C4Amount`.
   Disabled inputs fire no events and cannot be typed in, so the official
   program can only ever save them empty/zero. The fixture steps that produced
   `SAMPLE BANK` / `87,687` typed into disabled inputs — something no real user
   can do — and only the emulator accepted them.
5. **`txtPg4Sc3I2TotalDeductions`: real capture 2,181,125 vs buwiz 0 —
   harness artifact; buwiz is correct.** The official compute chain is
   `computeItem18and33()`:

   ```
   $_Id('frm1702RT:txtPg4Sc3I2TotalDeductions').value = $_Id('frm1702RT:txtPg3Sc1I18TotalOrdinaryAllowable').value;   // transient copy, line 8255
   ...
   var totalItem18 = getValAmount('txtPg3Sc1I18TotalOrdinaryAllowable')
   var totalItem33 = getValAmount('txtPg2Pt4I33TotalGross');
   if(totalItem18 > totalItem33){ ...keeps the copy... }
   if(totalItem18 <= totalItem33){
       $_Id('frm1702RT:txtPg4Sc3I1GrossIncome').value = 0;
       $_Id('frm1702RT:txtPg4Sc3I2TotalDeductions').value = 0;      // line 8270
       $_Id('frm1702RT:txtPg4Sc3I3NetOperatingLoss').value = 0;
   ```

   For this fixture the final inputs are `txtPg3Sc1I18TotalOrdinaryAllowable` =
   2,181,125 and `txtPg2Pt4I33TotalGross` = 4,250,500 (both matching in the
   buwiz plaintext), so `totalItem18 <= totalItem33` and the official end state
   is **0 — exactly what buwiz writes**. The captured 2,181,125 is the
   transient intermediate value from line 8255 frozen mid-compute: the error
   storm described above interrupts event chains in the driven page, so the
   save ran on a partially-computed form. Not a buwiz defect.

No REAL BUWIZ DEFECT was found in the #99 comparison set.

## #792: 0605 and 1707 answers with real captures and quoted official lines

The regression fixtures the issue asked for already exist in main: the merged
capture store (`crates/bir-core/tests/mshta-oracle/`, PR #819) contains real
mshta captures for `0605-12312025090203` and for three `1707v2021` fixtures
(`1707-06302025`, `1707-07152025`, `1707-08292025`) plus three 1707A. The
captures confirm the issue's findings:

1. **0605 `AtcCode1..144`**: the real capture `0605-12312025090203.mshta.xml`
   contains exactly 240 records including every `AtcCode1` … `AtcCode144`
   (indices 1-144 contiguous). Official creation chain: choosing a Tax Type
   radio runs `getTaxTypeCode()`, which calls `ATCList()` (BIR-Form0605.hta
   lines 3104-3110):

   ```
   if (d.getElementById('TaxTypeCode'+i).checked == true )
   {
       d.getElementById('txtTaxTypeCode').value = d.getElementById('TaxTypeCode'+i).value;
       d.getElementById('txtATCCode').value ='';
       cancelTaxTypeCode();
       ATCList();
       return;
   }
   ```

   and `ATCList()` (lines 2994-3011) rebuilds the popup rows:

   ```
   function ATCList()
   {
       var i;
       getPopulateATC();
       $('#tbllistAtcCode').html("");
       for(i = 1 ; i < ATCnameCode.length ; i++  )
       ...
       $('#tbllistAtcCode').html(d.getElementById('tbllistAtcCode').innerHTML + "<tr class='atc' id='trAtcCode"+i+"'"+ ...)
   ```

   Key presence therefore depends on having chosen a Tax Type — exactly what
   buwiz models. ebirforms-offline's missing 144 records remain its own defect,
   not buwiz's.

2. **1707v2021 `txtPg2P4Sch2NoOfShares1` present with `0.00`**: the real
   captures contain `NoOfShares1` … `NoOfShares4` even where untouched. The
   official markup explains both the presence and the runtime type dispute
   (BIR-Form1707v2021.hta line 1610):

   ```
   <input type="number" id="frm1707:txtPg2P4Sch2NoOfShares1" name="frm1707:txtPg2P4Sch2NoOfShares1" type="text" value="0.00" class="checkSchedTwo"
          maxlength="20" size="35" style="text-align: right;" onblur="roundSharesNum(this);" />
   ```

   The element carries **two** `type` attributes (`number` then `text`) and a
   default `value="0.00"`. In the mshta IE runtime the input behaves as text,
   so the save loop serialises it like every other input, default included —
   hence present-with-`0.00` in real artifacts. WebKit-based runtimes honouring
   `type="number"` are the odd ones out, exactly as the issue suspected. buwiz
   matches the real runtime.

3. **Dynamic Schedule 2 rows**: the captures show added popup rows serialised
   as `frm1707:txtPg2Pt4S2_1Col1..4` in popup order before the popup subtotal
   records, matching buwiz's layout extension position.

The remaining follow-ups the issue lists are already tracked elsewhere:
regression fixtures exist (above), and the reusable proven-safe capture driver
is issue #832.
