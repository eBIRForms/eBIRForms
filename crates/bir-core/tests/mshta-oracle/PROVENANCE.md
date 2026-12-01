# Oracle evidence: provenance

Every `<stem>.mshta.xml` in this directory is the exact pre-encryption
plaintext the official eBIRForms package produced on **real Windows
mshta** (mshta.exe 11.00.20348.1, Windows Server 2022 build 20348.5622),
LF-normalized. The official package is the publicly downloadable BIR
offline package (BIRForms.exe sha256
b02be415704875d890e9d8b197ab46cf2d1554de5d0ed1b9a4887c312297346e),
run strictly offline with outbound network access for mshta blocked by
Windows Firewall. Fictitious taxpayer data only; nothing was ever
uploaded or submitted.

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

## Unproven fixtures

Two fixtures have no capture here because none exists:

- **1702RT-122025**, **1702RT-122025-more**: the official 1702RT page
  reproducibly crashes with `Out of stack space` script errors
  (BIR-Form1702RTv2018C.hta ~line 7200) partway through the driving in
  real mshta - across repeated attempts. No capture reaches a correctly
  saved state. (The smaller 1702RT-122025-small-loss fixture does not
  hit the crash and is captured cleanly.) They are named in the UNPROVEN
  table of `mshta_oracle_test.rs`, which fails if they silently pass.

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
