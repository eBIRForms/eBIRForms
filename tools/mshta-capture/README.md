# mshta re-capture: periodic gold-standard re-validation

The regression harness that runs in CI is `tools/official-xml/runtime.js`
plus `crates/bir-core/tests/mshta_oracle_test.rs`: it needs no Windows and
is proven byte-identical to real mshta for every cleanly-captured fixture.
This directory documents the **periodic re-validation** on real Windows
mshta - the gold standard that catches IE/mshta behaviors jsdom cannot
emulate (the `type=number` serialization quirk, legacy innerHTML whitespace,
real VBScript validation like `ValidateTinWChkDgt` that runtime.js stubs).

Re-validate when: the official package version changes, a new form family
is added, a computation-chain fix lands, or a release is cut.

## Machine and safety rules

- A Windows machine with the official Offline eBIRForms Package installed
  (the sweep used v7.9.6.x; record the exact version in the evidence).
  Fleet rules: `devin-fleet` first, claim a free machine, release when done.
- **Fictitious taxpayer data only. Never upload anything.** The capture
  stops at the pre-encryption plaintext; `Encrypt.exe`'s output is compared
  locally, never sent. Never press any Submit/Send/Upload control.
- Work in a scratch copy of the package, never the user's install.

## The capture protocol (as proven in the 2026-11-30 sweep)

Per fixture, driven by its `crates/bir-core/tests/sample-payloads/<stem>.steps.json`:

1. Open the form's HTA in mshta with a driver harness injected.
2. For each step in order, the driver log line format documents itself
   (see any `oracle-*.log` in the sweep evidence):
   - `set` steps: locate the element by id; log `type`, `disabled`,
     `readonly`; assign `.value` directly, then fire `keyup`, `change`,
     `blur` in order, logging the value after each event (blur often
     reformats: `99.995` -> `1,00.00`-class output). Fire the events even
     on disabled controls - but note this is exactly where the sweep's
     artifacts came from, see "Known failure modes" below.
   - `click` steps: click radios/checkboxes/buttons by id.
   - `call` steps: invoke the named page function.
   - `wait` steps: let page timers run.
3. Drive the validate + final-save flow; record every dialog text
   (validation success/failure is essential evidence - a capture without
   `Validation successful` is not a valid golden).
4. Capture the exact pre-encryption plaintext the form stages for
   `Encrypt.exe` (the sweep recovered it from the savefile/IAF staging
   directories; the wrapper log format `<timestamp>|<name>|<path>|exists=`
   documents the handoff), plus the ordinary savefile and the
   `saveXMLsubmit(true)` plaintext for stage-comparison.
5. LF-normalize a copy for the repo store; keep the raw bytes for
   whitespace analysis.

## Known failure modes (learned from the sweep - check before trusting a capture)

- **Validation never succeeds**: several 2026-11-30 fixtures saved in the
  unvalidated state because the programmatic driving never completed the
  validation flow (radios/labels/chains then record pre-validation values).
  A capture whose dialogs lack `Validation successful` must be re-driven,
  not trusted. Note some validations live in VBScript and are absent in
  jsdom - TIN checksum (`ValidateTinWChkDgt`) only bites on real mshta.
- **Script crashes**: `Out of stack space` (1702RT/1800), `The system
  cannot find the file specified` (1700) - the capture is a crashed state.
- **Incidental UI state**: `txtCurrentPage` reflects wherever the driver
  left the UI; compare it loosely or drive deterministically.
- **Input-driving failures**: values that never landed (`1.00` for a 1.5M
  input in the 1706 FMV capture). Sanity-check captured values against the
  steps before accepting the golden.

## Comparing

`crates/bir-core/tests/mshta_oracle_test.rs` compares newline-normalized
positional records - never raw bytes (CRLF/LF is non-uniform inside the
official package itself). Update goldens only through the evidence
standard in `tools/official-xml/ORACLE.md`: independent evidence, never
buwiz's own output.

## Status

The original 2026-11-30 driver was authored ad-hoc inside the sweep's
Windows session. A recovery attempt on 2026-12-01 found the sweep machine's
workspace (`C:\Users\Administrator\repos\allforms-oracle-job\`) wiped -
the original is unrecoverable. Its protocol is fully documented by the
`oracle-*.log` files in the sweep evidence (unlisted gist
bf24e73ee1918cfa8c1fb3d1b4658d3b). A re-authored driver built to this
protocol is expected on branch `try/mshta-capture-driver`; when it lands,
it moves into `tools/mshta-capture/driver/` here and this note goes away.
