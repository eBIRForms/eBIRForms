# 1702-RT / 0605 / 1707 real-mshta oracle findings

Date: 2026-12-02. Machine: Windows Server 2022 build 20348.5622, SysWOW64 mshta
11.00.20348.1. Package: official Offline eBIRForms v7.9.6.2.1 (zip sha256
28fab6775ef8b8d37f2ba09e178b7badc84572c9436378f729d3f31ecffdfe1b), fictitious
data only, nothing submitted. Harness: the sweep harness kept on the capturing
machine (not committed; issue #832 tracks shipping a proven-safe driver).

## Network block: mechanism, probe, negative control (evidence committed)

The block uses no Windows Firewall rules — the firewall profiles on these
machines are disabled, which makes per-program firewall rules inert. Three
mechanisms instead:

1. every BIR host the package names is null-routed to `0.0.0.0` in the hosts
   file — no HTTP stack can resolve them;
2. the WinINET proxy is set to the dead local port `127.0.0.1:9` — honoured by
   MSXML2.XMLHTTP and the native `XMLHttpRequest` the forms' scripts use;
3. in the harness's script copies, the upload helper `RenameAndSendFile` and
   every HTTP object (XMLHttpRequest, MSXML2/ServerXMLHTTP/WinHttp
   ActiveXObject classes) are stubbed to logged no-ops that pass through only
   non-`http(s)` URLs — covering the WinHTTP-based stacks that bypass the
   WinINET proxy entirely.

Committed probe evidence in `evidence/`:

- `probe-network-block.hta` — probes every HTTP stack mshta can use against a
  harmless control host and the real BIR hosts, cache-busted. Writes
  `probe-output.txt` relative to mshta's working directory — run it with the
  evidence folder as cwd.
- `probe-output.txt` — the output with the block in place (cache-bust query
  tokens vary per run; excerpt):

  ```
  MSXML2.XMLHTTP [wininet] http://example.com/?cb=6161920428a -> FAIL err=-2146697211 The system cannot locate the resource specified.
  MSXML2.XMLHTTP [wininet] http://www.birgovph.com/?cb=6161920428b -> FAIL err=-2146697211 The system cannot locate the resource specified.
  MSXML2.ServerXMLHTTP [winhttp] http://example.com/?cb=6161920428c -> status=200 len=577
  MSXML2.ServerXMLHTTP [winhttp] http://www.birgovph.com/?cb=6161920428d -> FAIL err=-2147012889 The server name or address could not be resolved
  MSXML2.ServerXMLHTTP [winhttp] http://ws1.birgovph.com/?cb=6161920428e -> FAIL err=-2147012889 The server name or address could not be resolved
  WinHttp.WinHttpRequest.5.1 [winhttp] http://example.com/?cb=6161920428f -> status=200 len=577
  WinHttp.WinHttpRequest.5.1 [winhttp] http://www.bir.gov.ph/?cb=6161920428g -> FAIL err=-2147012889 The server name or address could not be resolved
  ```

  Read it as: every path to a BIR host fails on every stack; the WinINET stack
  fails for all hosts; the WinHTTP stacks reach only non-BIR hosts (proxy
  bypassed by design) — for those, the in-page stubs (mechanism 3) are the
  control inside harness copies. The two `status=200` lines on the control
  host double as proof that the probe itself works.
- `negative-control.ps1` / `probe-control.vbs` / `negative-control.txt` — the
  negative control ordered for this review: with the block in place the probe
  fails (`FAIL err=-2146697211`); with the WinINET proxy removed it succeeds
  for the harmless host (`status=200 len=577`); the block was then restored
  and the probe fails again, with `ProxyEnable=1 ProxyServer=127.0.0.1:9`
  verified before and after. Firewall profiles were never touched.

Probe timing honesty: a probe of the same three stacks was run before this
job's first capture batch (`evidence/probe-output-2026-12-02-firstbatch.txt`
shows the WinINET failure plus the by-design control-host success on the
WinHTTP stacks; `evidence/probe-output-2026-12-02-birhosts-winhttp.txt` shows
the BIR hosts unresolvable on those stacks), and the committed
`probe-output.txt` is the re-run made for this commit. The
block state (hosts entries, proxy setting) is persistent machine state,
identical across all batches of this job; every capture batch ran in the same
proven-blocked state.

### How we know nothing was submitted

1. The driven steps call only `saveXMLsubmit(true)` and
   `saveEncryptedProfile(true)`. Quoting the official source
   (BIR-Form1702RTv2018C.hta line 9931):

   ```
   function saveEncryptedProfile(isFromSubmit) {
       // 2015/03/31 - Added isFromSubmit parameter - optional parameter
       var isSaveSuccessful = saveXML(true);
   ```

   The argument is a UI-flow flag (it only selects which save prompt appears);
   the full body (6095 chars) contains no `sendEmail`, no `RenameAndSendFile`,
   no `XMLHTTP`, no `WinHttp`, no SFTP reference — it writes files and invokes
   the local Encrypt helper. `saveXMLsubmit`'s body is likewise network-free.
2. The only transmission path in the package is `RenameAndSendFile` (called
   once, inside `sendEmail`, line 9266) wired exclusively to the onclicks of
   the online Submit confirmation button (`ebirOnlineConfirmSubmit`, line
   4428) and the enrollment Yes button (`ebirEnrollYes`, line 4453). Neither
   button is pressed by any fixture step or by the harness.
3. In the harness copies `RenameAndSendFile` is additionally stubbed to a
   logged no-op; no `blocked RenameAndSendFile` line appears in any capture
   log because it is never invoked — consistent with the wiring above.
4. The hosts/proxy block above is the independent machine-level control,
   proven by the committed probe.

## The "Out of stack space" / 1702-RT capture question: what is shown and what is not

Runs and their outcomes, exactly:

| run | reached save? | evidence |
|---|---|---|
| #89 human verification (179 steps, hand-driven with clicks through IE script prompts) | yes — "Validation successful", save completed | the issue's own comment |
| original sweep driven run, `1702RT-122025-small-loss` | yes — clean capture, in the store | `1702RT-122025-small-loss.mshta.xml` |
| original sweep driven runs, `1702RT-122025` and `1702RT-122025-more` | no — crash/"Out of stack space" recorded | UNPROVEN table |
| this session's driven runs of `-more` (6 batches: standard, legacy-step variants, and a human-pace run at 1.2-1.8 s/step with a 9-minute window) | no — modal script-error dialogs appear at page init before harness logging starts; zero oracle log lines ever written in any batch, and pacing made no difference (367 auto-dismissed dialogs in the human-pace run vs ~295 in a fast run) | `evidence/dialog-watcher.log` (auto-dismissal record of the human-pace run) |
| pristine unmodified form opened in mshta, no harness | page renders fully; no script-error dialog observed in the minutes it was watched | visual check on the machine display — a screenshot observation, not a driven run |
| zero-step control: harness copy with the step list emptied | script-error dialogs still appear (21 dismissals in 75 s) with no steps at all | `evidence/dialog-watcher-zero.log` |

What is shown: the errors are produced inside the harness-instrumented copy —
they occur at initialization, with zero steps, so they cannot be caused by the
step snippets. The injected compatibility/network shims are the only difference
from the pristine page at init time. What is NOT shown: whether a person
filling this exact form by hand at normal speed ever sees an error — no such
run exists (the human-pace driver run never got past the init-time dialogs, so
it says nothing about hand use; the #89 run saw IE's slow-script prompts but
completed). This document therefore does not claim the errors are impossible
for real users — only that they have not been observed outside the
harness-instrumented copy, and that the pristine page loads cleanly.

Corrections to earlier wording: the init-time errors with zero steps rule out
"modern-JS step snippets" as the cause (they never execute); the earlier test
comment attributing the failure partly to step snippets has been corrected.
The trigger mechanism of the init-time error itself is NOT SHOWN — candidates
are the injected shims interacting with the IE=edge page init, but no minimal
repro has been isolated. The `1702RT-122025` and `1702RT-122025-more` fixtures
stay UNPROVEN; producing clean captures is driver work owned by issue #832.

## #99: the "more rows" save differences, verdict per item

Comparison inputs: the real-mshta capture quoted in the issue (produced by the
original sweep's driven run — the run that reached a save but, per the section
above, inside the error-storming harness copy) vs buwiz plaintext at main for
`1702RT-122025-more`.

1. **CRLF vs LF line endings — VERDICT: fact of the official artifact, no
   content difference.** The raw real-mshta outputs use CRLF: byte counts on
   this machine's raw captures — `0605-12312025090203` finalsave: 242 CR / 242
   LF in 14,129 bytes; `1702RT-122025-small-loss`: 260 CR / 260 LF in 22,282
   bytes; `1707-06302025`: 146 CR / 146 LF in 12,923 bytes. Of 79 raw
   finalsave files, 64 have CR count == LF count > 0 (CRLF), 10 have no line
   breaks at all, 5 mixed. The store copies are LF-normalized (0 CR), so the
   gate cannot see this — stated here as the gate's known blind spot. buwiz
   plaintext is LF; whether the byte-level difference matters to the BIR
   backend is NOT SHOWN.
2. **Trailing `0` after the rights trailer / `escape()`d values — VERDICT:
   expected save-path difference (official behavior we must match per-stage,
   not a defect).** Per hexuria's correction comment on the issue: the
   SFTP-upload/pre-encryption path writes trailer `BIR 2014.0` and plain
   values; the ordinary save writes `BIR 2014.` and `escape()`d values. The
   comparison must pair like stages; the issue's original comparison mixed
   them.
3. **Part III item 23 Cash/Bank Debit Memo fields — VERDICT: REAL BUWIZ
   DEFECT candidate, issue [#851](https://github.com/eBIRForms/eBIRForms/issues/851).**
   The official inputs are disabled in the markup itself (line 1027):

   `<input disabled ="disabled" id="frm1702RT:txtPg1Pt3I23DebitMemoC1" ...>`

   (same for `...C2`, `...C3Date`, `...C4Amount`), so the official artifact
   can only ever carry them empty — while buwiz's catalog
   (`crates/bir-core/data/agent-forms/1702rt-v2018c.json`) binds them to
   `/payment_details/0/*` payload paths, so buwiz can file `SAMPLE BANK` /
   `87,687` where the official program can file nothing. Whether buwiz should
   copy the disabling or keep a deliberate superset is the owner's call;
   either way it is now a tracked decision, not an accident.
4. **`txtPg4Sc3I2TotalDeductions` (real capture 2,181,125 vs buwiz 0) —
   VERDICT: NOT SHOWN either way; the earlier "transient frozen mid-compute"
   explanation is retracted as untested.** Facts that are shown: the official
   compute `computeItem18and33()` (BIR-Form1702RTv2018C.hta lines 8255-8274)
   copies `txtPg3Sc1I18TotalOrdinaryAllowable` into the deductions field and
   then zeroes it when `totalItem18 <= totalItem33`; for this fixture's final
   inputs item18 is 2,181,125 and item33 is 4,250,500, so a completed compute
   ends at 0 — the buwiz value. However the existing clean real capture
   (`1702RT-122025-small-loss`) shows all three schedule-3 fields at 0 with
   item18 = 150 > item33 = 29, an outcome *neither* branch of that function
   produces — proving the final values of these fields in real captures depend
   on event ordering in the driven run in ways this analysis has not
   untangled. Whether buwiz's deterministic 0 matches what a careful human
   user would file is NOT SHOWN; it needs a clean driven capture (#832) or a
   hand-driven run.

## #89: verification of the "add more rows" sample on the real program

Verdict: partially shown. What is shown: the human 179-step verification
described in the issue reached "Validation successful" and a completed save on
the real program; the init-time error storm is a harness-copy phenomenon
(zero-step control, above), so it does not contradict the human result. What
is NOT shown: a driver-driven clean capture of the same steps — every driven
attempt so far dies at the init-time dialogs before the first step. The
fixture remains UNPROVEN with the exact-count assertion unchanged.

## #792: 0605 and 1707, verdict per row of the issue's table

The regression fixtures the issue asked for exist in main since #819:
`0605-12312025090203.mshta.xml` and three `1707v2021` captures in the store.

1. **0605 ATC popup keys — VERDICT: confirmed exactly as the issue says
   (buwiz correct; ebirforms-offline's defect, not buwiz's).** The store
   capture holds exactly 240 records including contiguous `AtcCode1` …
   `AtcCode144`. Official creation chain, BIR-Form0605.hta: choosing a Tax
   Type radio runs `getTaxTypeCode()`, which calls `ATCList()` (lines
   3104-3110):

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

   `ATCList()` (lines 2994-3011) rebuilds the popup rows:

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

2. **0605 interaction dependence — VERDICT: confirmed by the same quoted
   chain** (`AtcCode*` keys exist only after a Tax Type choice because
   `ATCList()` builds them; `TaxTypeCode*` radios are generated at form load).
3. **1707v2021 row-1 shares key — VERDICT: confirmed, with a correction to
   the earlier text here.** Corrected facts: the fixture for `1707-06302025`
   types rows 1-3 only and never touches row 4; its real capture nevertheless
   carries `frm1707:txtPg2P4Sch2NoOfShares4 = 0.00` — the markup default —
   proving the save loop writes the key even when untouched. (Rows 1-3 hold
   the typed values `1,000.000`, `12,345.679`, `10.000`.) Official markup
   (BIR-Form1707v2021.hta line 1610):

   ```
   <input type="number" id="frm1707:txtPg2P4Sch2NoOfShares1" name="frm1707:txtPg2P4Sch2NoOfShares1" type="text" value="0.00" class="checkSchedTwo"
          maxlength="20" size="35" style="text-align: right;" onblur="roundSharesNum(this);" />
   ```

   The input carries duplicate `type` attributes (`number` then `text`) and
   `value="0.00"`; in the mshta IE runtime it behaves as text and serializes
   like every other input — present-with-default in real artifacts.
4. **1707v2021 dynamic Schedule 2 rows — VERDICT: confirmed by the store
   captures** — added popup rows serialize as `frm1707:txtPg2Pt4S2_1Col1..4`
   in popup order before the popup subtotal records, matching buwiz's layout
   extension position.
5. **Artifact stages — VERDICT: confirmed and now written into the comparison
   rules** — ordinary savefile, `saveXMLsubmit(true)` plaintext and
   pre-encryption plaintext differ in trailer and escaping (see #99 item 2);
   comparisons must pair like stages. The store captures are all the
   pre-encryption stage.
6. **Bytes/container — VERDICT: confirmed as far as line endings** — the CR
   byte counts above quantify the CRLF container of raw artifacts; the deeper
   byte-level questions (exact separator whitespace per form) are NOT SHOWN
   beyond what the store captures already pin byte-for-byte.

The remaining follow-ups the issue lists are tracked: regression fixtures
exist in main; the reusable proven-safe capture driver is issue #832.
