# Oracle evidence: provenance

Every `<stem>.mshta.xml` in this directory is the exact pre-encryption
plaintext the official eBIRForms package produced on **real Windows
mshta** (mshta.exe 11.00.20348.1, Windows Server 2022 build 20348.5622),
LF-normalized. The official package is the publicly downloadable BIR
offline package (BIRForms.exe sha256
b02be415704875d890e9d8b197ab46cf2d1554de5d0ed1b9a4887c312297346e),
run strictly offline with outbound network access for mshta blocked by
three independent mechanisms (no Windows Firewall involvement - the
firewall profiles on these machines are disabled, which makes
per-program firewall rules inert): (1) every BIR host the package names
is null-routed to 0.0.0.0 in the hosts file, so no HTTP stack can
resolve them; (2) the WinINET proxy is set to the dead local port
127.0.0.1:9, which the MSXML2.XMLHTTP / native XMLHttpRequest stack
honours; (3) in the harness's script copies the upload helper
RenameAndSendFile and every HTTP object are stubbed to logged no-ops,
which covers the WinHTTP-based stacks that bypass the proxy. The block
is proven before capture batches by a probe that must fail (probe
script, outputs and a negative control are committed in
docs/proof/1702rt-0605-1707-oracle/evidence/). Fictitious taxpayer data
only; nothing was ever uploaded or submitted - the driven paths
(saveXMLsubmit(true), saveEncryptedProfile(isFromSubmit)) contain no
network call, and the only transmission path in the package,
RenameAndSendFile (called once, inside sendEmail, line 9266) is wired
exclusively to the onclicks of the online Submit confirmation button
(ebirOnlineConfirmSubmit, line 4428) and the enrollment Yes button
(ebirEnrollYes, line 4453) - neither was ever pressed or invoked.

One honesty note on WHEN the machine block existed: the hosts
null-routes and dead-proxy block were put in place on 2026-12-01 AFTER
the firewall-profiles-ineffective discovery, and the upload-binary stubs
(cFTPSend.exe, ebfSFTP.exe, WinSCP.exe - log-only, exit 1, credentials
masked) plus the extended probe over all 14 BIR hosts through WinINET,
WinHTTP and raw TCP were added on 2026-12-02. The captures in this store
were made 2026-11-30/12-01 - for them the accurate statement is: not
sent by the driven path (code analysis; the driven functions contain no
network call and the only transmission path is wired to two online
buttons never pressed); the machine block was not in place. No positive
evidence of any transmission exists (no success dialog, no upload log,
no DNS cache residue), but nothing stronger is claimed.

One honesty note on what this evidence proves: the driving steps derive
from buwiz's own fixture corpus, so the INPUTS are not independent of
buwiz - what is independent is the official program itself: its
computation, formatting, rounding and serialization chains produced
these bytes, and they are compared against buwiz's output for the same
inputs. A defect in a fixture's inputs would not be caught here; a
defect in buwiz's computation would be.

There is no other evidence class. Earlier revisions of this directory
carried `<stem>.oracle.xml` files produced by executing the official
scripts through the jsdom-based `tools/official-xml/runtime.js` emulator;
those were byte-identical to buwiz's own output and therefore not
independent evidence of anything. They are removed. No file here is
emulator output, and the comparison test uses only real captures.

## Capture runs

Captures come from these runs of the sweep harness (copies of the
official package with a logging encryption wrapper that saves the exact
pre-encryption plaintext), all on the machine and OS build above:

- 2026-11-30 all-forms sweep (original driver) - most fixtures
- 2026-12-01 re-capture batches with the fixed driver: radios checked by
  `checked`+click/change/blur events instead of `.value` assignment, and
  no `change` event fired on button/anchor elements (legacy IE throws on
  anchors) - 1701 x2, 1601FQ, 1700 x3, 1604C, 1706, 1702RT-small-loss,
  1702Q, 1606 among others
- 2026-12-01 legacy-DOM probe captures for fixtures whose jsdom-authored
  steps use web APIs that cannot exist in legacy mshta, driven with the
  same inputs by the legacy-equivalent mechanism a real user's actions
  produce:
  - 2000-062025: the ATC-selection step uses `new Event()` +
    `dispatchEvent`, unsupported in legacy JScript; driven instead with
    `selectedIndex` + `fireEvent('onchange')`. Verdict on the disputed
    `txtTax14`: with the row driven, the official form computes
    **6,059.86 - exactly what buwiz produces**. The stored capture's
    6,057.86 was the un-driven-row artifact.
  - 2200A/M/P/T x6: the fixture step assigns `innerHTML` on the RDO
    `<select>`, which in legacy IE silently drops the existing options
    (the official form populates them from xml/rdo.xml at init); driven
    instead by setting the select value directly. All six captures match
    buwiz with zero differing values.
  - 1606-06152025: `txtLess` is a disabled input; legacy IE never fires
    events on disabled controls, so the format chain never ran. Driven
    by enabling the input first (what official validation does before
    lock-down). Capture matches buwiz's formatted `1,000.00`.
  - 1601FQ-2025Q2: the capture includes the driver's final navigation
    back to page 1 (`txtCurrentPage` set to 1 + `goToPage()`), matching
    the state a user is in before saving; every other value was computed
    by the official form itself.


## Per-capture provenance

Every capture below compared equal to the buwiz plaintext on every
key (LF-normalized positional records) at selection time, with zero
un-allowlisted differences. "Validation successful dialog in driver
log" means the harness log for that capture records the official
page's own validation-success dialog text. For captures marked
"not recorded", the 2026-11-30 harness did not log dialog texts;
what is true for every row is that the final-save artifacts were
produced and the capture matches the validated-state computation
byte for byte - unvalidated or crashed captures compare different
and were excluded.

| fixture | capture harness / run | validation-success dialog in driver log |
|---|---|---|
| 0605-12312025090203 | 2026-11-30 sweep (original driver) | not recorded |
| 0619E-062025 | 2026-11-30 sweep (original driver) | not recorded |
| 0619F-062025WF | 2026-11-30 sweep (original driver) | not recorded |
| 1600PT-062025 | 2026-11-30 sweep (original driver) | yes |
| 1600PT-072025 | 2026-11-30 sweep (original driver) | yes |
| 1600PT-082025 | 2026-11-30 sweep (original driver) | yes |
| 1600VT-062025 | 2026-11-30 sweep (original driver) | yes |
| 1600VT-072025 | 2026-11-30 sweep (original driver) | yes |
| 1600VT-082025 | 2026-11-30 sweep (original driver) | yes |
| 1600WP-06152025 | 2026-11-30 sweep (original driver) | yes |
| 1600WP-07012025 | 2026-11-30 sweep (original driver) | yes |
| 1600WP-08312025 | 2026-11-30 sweep (original driver) | yes |
| 1601C-062025 | 2026-11-30 sweep (original driver) | not recorded |
| 1601EQ-2025Q1 | 2026-11-30 sweep (original driver) | yes |
| 1601FQ-2025Q2 | 2026-12-01 fixed driver + final page-back navigation step (altered steps) | yes |
| 1602Q-2025Q3 | 2026-11-30 sweep (original driver) | yes |
| 1603Q-2025Q3 | 2026-11-30 sweep (original driver) | yes |
| 1604C-2025 | 2026-12-01 re-capture (fixed driver) | not recorded |
| 1604E-2025 | 2026-11-30 sweep (original driver) | not recorded |
| 1604F-2025 | 2026-11-30 sweep (original driver) | not recorded |
| 1606-06152025_T123456 | 2026-12-01 fixed driver, txtLess enabled before typing (altered steps) | yes |
| 1700-2025 | 2026-12-01 re-capture (fixed driver) | yes |
| 1700-2025-joint | 2026-12-01 re-capture (fixed driver) | yes |
| 1700-2025-others | 2026-12-01 re-capture (fixed driver) | yes |
| 1701-122025 | 2026-11-30 sweep (original driver) | not recorded |
| 1701-122025-joint | 2026-11-30 sweep (original driver) | not recorded |
| 1701A-122025 | 2026-11-30 sweep (original driver) | yes |
| 1701A-122025-joint | 2026-12-01 re-capture (fixed driver) | yes |
| 1701A-122025-joint-many | 2026-12-01 re-capture (fixed driver) | yes |
| 1701A-122025-joint-more | 2026-12-01 re-capture (fixed driver) | yes |
| 1701A-122025-more | 2026-11-30 sweep (original driver) | yes |
| 1701MS-122025 | 2026-11-30 sweep (original driver) | yes |
| 1701MS-122025-special | 2026-11-30 sweep (original driver) | yes |
| 1701Q-2025Q2 | 2026-11-30 sweep (original driver) | not recorded |
| 1702EX-122025 | 2026-11-30 sweep (original driver) | yes |
| 1702EX-122025-popups | 2026-11-30 sweep (original driver) | yes |
| 1702MX-0625-fiscal | 2026-11-30 sweep (original driver) | not recorded |
| 1702MX-1225 | 2026-11-30 sweep (original driver) | not recorded |
| 1702MX-1225-sched6 | 2026-11-30 sweep (original driver) | not recorded |
| 1702Q-2025Q2 | 2026-12-01 re-capture (fixed driver) | yes |
| 1702RT-122025-small-loss | 2026-12-01 re-capture (fixed driver) | not recorded |
| 1706-03152025_T123456 | 2026-12-01 re-capture (fixed driver) | yes |
| 1707-06302025 | 2026-11-30 sweep (original driver) | yes |
| 1707-07152025 | 2026-11-30 sweep (original driver) | yes |
| 1707-08292025 | 2026-11-30 sweep (original driver) | yes |
| 1707A-12312023 | 2026-11-30 sweep (original driver) | yes |
| 1707A-12312024 | 2026-11-30 sweep (original driver) | yes |
| 1707A-12312025 | 2026-11-30 sweep (original driver) | yes |
| 1800-03102025 | 2026-11-30 sweep (original driver) | yes |
| 1800-03112025 | 2026-11-30 sweep (original driver) | yes |
| 1801-06052025 | 2026-11-30 sweep (original driver) | yes |
| 1801-09152025 | 2026-11-30 sweep (original driver) | yes |
| 1801-09162025 | 2026-11-30 sweep (original driver) | yes |
| 2000-062025 | 2026-12-01 fixed driver, ATC select driven by legacy fireEvent instead of dispatchEvent (altered steps) | not recorded |
| 2000OT-06152025 | 2026-11-30 sweep (original driver) | yes |
| 2000OT-06162025 | 2026-11-30 sweep (original driver) | yes |
| 2200A-03142025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2200AN-06302025 | 2026-11-30 sweep (original driver) | yes |
| 2200C-06302025 | 2026-11-30 sweep (original driver) | yes |
| 2200M-03132025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2200M-03142025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2200P-03132025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2200P-03142025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2200S-06292025 | 2026-11-30 sweep (original driver) | yes |
| 2200S-06302025 | 2026-11-30 sweep (original driver) | yes |
| 2200T-03142025 | 2026-12-01 fixed driver, RDO select driven by value-selection instead of the fixture's innerHTML assignment (altered steps) | not recorded |
| 2550M-062022 | 2026-11-30 sweep (original driver) | not recorded |
| 2550M-072022 | 2026-11-30 sweep (original driver) | not recorded |
| 2550M-082022 | 2026-11-30 sweep (original driver) | not recorded |
| 2550M-092022 | 2026-11-30 sweep (original driver) | not recorded |
| 2550Q-122025Q1 | 2026-11-30 sweep (original driver) | not recorded |
| 2550Q-122025Q1-schedules | 2026-11-30 sweep (original driver) | not recorded |
| 2550Q-122025Q1-specify | 2026-11-30 sweep (original driver) | not recorded |
| 2551Q-122025Q1 | 2026-11-30 sweep (original driver) | not recorded |
| 2552-03122025 | 2026-11-30 sweep (original driver) | not recorded |
| 2552-03142025 | 2026-11-30 sweep (original driver) | not recorded |
| 2553-122025Q1 | 2026-11-30 sweep (original driver) | not recorded |

## Unproven fixtures

Two fixtures have no capture here because none exists:

- **1702RT-122025**, **1702RT-122025-more**: no clean capture exists.
  What is shown: the harness-instrumented copy of the page throws
  init-time "Cannot assign to variable" script-error dialogs even with
  ZERO steps (zero-step control), before any harness logging starts, so
  no capture of these fixtures ever reaches a save in the instrumented
  copy; the earlier sweep recorded "Out of stack space" errors on these
  two. What is NOT shown: whether the pristine page has any defect - it
  loads without observed errors when opened without the harness (visual
  observation only). The smaller 1702RT-122025-small-loss fixture has a
  capture in this store (validation-success not recorded for it). The
  two fixtures are named in the UNPROVEN table of mshta_oracle_test.rs,
  which fails if they silently pass; producing clean captures is driver
  work owned by issue #832.

## No accepted differences

Earlier revisions allowed the 1701A `txtDisabledOnSave` /
`txtEnabledOnSave` keys to diverge, on the theory that correct official
operation populates them after validation. The fixed-driver re-captures
of all three 1701A fixtures - validation successful, radios correctly
checked - record both keys **empty**, byte-identical to buwiz. The
populated lists of the first sweep were artifacts of unvalidated,
mis-driven captures. The allowlist is empty and shrink-enforced: any
divergence is now a test failure.

## Byte equality note
Comparison is positional records on LF-normalized text. mshta writes
CRLF and buwiz writes LF; container whitespace is never a correctness
criterion. On legacy-JScript semantics: `IE=edge` mshta rounds `toFixed`
exactly like legacy mode in every probed case except `(1e21).toFixed(2)`
(see `docs/proof/814/mshta-rounding.md` on PR #817).
