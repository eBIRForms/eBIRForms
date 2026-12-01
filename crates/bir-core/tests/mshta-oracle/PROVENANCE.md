# Oracle evidence: provenance and per-fixture root causes

The comparator in `mshta_oracle_test.rs` proves every sample plaintext
against the best available independent evidence of official behavior.
Two evidence classes live in this directory:

- `<stem>.mshta.xml` - the exact pre-encryption plaintext the official
  eBIRForms package produced on **real Windows mshta**, LF-normalized,
  captured 2026-11-30 in the all-forms sweep (methodology and raw tree:
  https://gist.github.com/hexuria/bf24e73ee1918cfa8c1fb3d1b4658d3b).
  Fictitious taxpayer data only; nothing was uploaded.
- `<stem>.oracle.xml` - the corrected authoritative golden for fixtures
  whose mshta capture is corrupted: the output of executing the **official
  form scripts** through `tools/official-xml/runtime.js` (legacy-JScript
  `toFixed` emulation included) driven by the fixture's steps. This is
  independent evidence: the computation runs inside BIR's own code, not
  buwiz's. Present only for the 18 fixtures listed below plus
  1601FQ/1706 (special handling, also below).

For fixtures with only `.mshta.xml`, the capture is clean evidence.
Byte/container whitespace is never a correctness criterion (CRLF/LF is
non-uniform inside the official package itself); comparison is
newline-normalized positional records.

## Why 20 fixtures needed correction

The sweep drove the official page programmatically (set value + fire
keyup/change/blur). For these fixtures the capture does not represent
correctly-driven official behavior, proven by the sweep's own validation
evidence and confirmed by runtime.js re-execution being byte-identical to
buwiz:

| Fixture(s) | Root cause (documented in the sweep capture itself) |
|---|---|
| 1702RT x2 | repeated `Out of stack space` script errors (lines 7199/7582) in the official page under mshta - the capture is a crashed-script state |
| 1700-2025-others | `SCRIPTERROR: The system cannot find the file specified` - the official page crashed in the sweep environment |
| 1702Q-2025Q2 | official validation rejected the run: dialog `Please enter Contact Number on Item 10` - the driver never registered the phone input |
| 1701-122025 x2, 2000, 2200A/M/P/T x6 | validation never succeeded (no validation dialog at all): the save was captured in the unvalidated state, with radios/chains in their pre-validation values |
| 1604C-2025 | validation unsuccessful, no dialog - same unvalidated-state class; the `txt12` capture shape (`4.00` for a 4,321.56 input) is the incomplete-chain artifact |
| 1606-06152025 | validation succeeded, but the `txtLess` capture is unformatted (`1000`); the official format chain is engine-independent string code, so non-formatting means the chain never ran for that field in that capture - driving artifact. runtime.js executes it: `1,000.00`, matching buwiz |
| 1706-03152025 | FMV input driving failed (`1.00` captured for a 1.5M input); cross-validated in PR #814 by official-script execution: byte-identical to buwiz |

In all of these, executing the official scripts driven by the fixture
steps produces output **byte-identical to buwiz plaintext** - the
computation and serialization chains are correctly replicated.

## Special handling

- `1601FQ-2025Q2`: the mshta capture is correct except `txtCurrentPage`,
  where the capture driver incidentally navigated to page 2 (the
  steps-driven state is page 1; the jsdom capture agrees). `.oracle.xml`
  is the mshta capture with that one key corrected. Note jsdom cannot
  arbitrate rate-field whitespace (it preserves attribute whitespace real
  IE normalizes), so the no-leading-space evidence is mshta-only (PR #814).
- `1706-03152025_T123456`: `.oracle.xml` is the runtime.js execution, as
  cross-validated in PR #814.

## The one documented accepted difference (1701A x3)

The official application records which inputs were enabled/disabled after
its validate-and-lock flow into `frm1701A:txtDisabledOnSave` /
`txtEnabledOnSave` (BIR-Form1701A.hta lines 5097-5120: the lists are built
from `$(".disabledInputs")` / `$(".enabledInputs")` classes that only exist
after validation marks them). The sweep's successful-save mshta captures
(`Saved!` dialog) carry the populated lists; buwiz writes the keys empty.

This is a real artifact difference, deliberately accepted: the keys are
present so key-sequence parity holds; the values are reload-time UI state
with no filing semantic (the BIR backend parses records by key); faithful
reproduction requires porting the form's entire enablement/validation flow.
These 6 keys are the whole remaining allowlist in `mshta_oracle_test.rs`.
