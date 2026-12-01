# mshta re-capture: periodic gold-standard re-validation

**Network safety first: the capture driver never contacts the BIR, any
relay, or any network host.** `driver/run-capture.ps1` refuses to start
unless an enabled outbound-block Windows Firewall rule exists for BOTH
`System32\mshta.exe` and `SysWOW64\mshta.exe` (it prints the rule names
it verified). Inside the page, `driver.js` stubs the upload helper
(`RenameAndSendFile`), `XMLHttpRequest`, and every HTTP ActiveX object to
logged no-ops, and the step files never invoke the online submit path.
The official package is used strictly offline.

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

## The driver

`driver/` holds the re-authored capture driver (the original 2026-11-30
sweep driver was lost when the sweep machine's workspace was wiped; it was
re-authored on 2026-12-01 to the protocol the sweep logs document, then
validated end-to-end against real mshta on form 0605 with fictitious data -
see `driver/evidence-0605/` and `driver/README.md`). The runner copies the
official runtime into a sandbox, injects `driver.js`, instruments the copied
`eBIRTools.vbs` so the plaintext handed to `EncryptFile` is copied out
before encryption, captures dialogs verbatim, and never presses
Submit/Send/Upload. The official package, Windows `mshta.exe` and
`Encrypt.exe` are runtime inputs, never repository files.

## One corpus, two engines

The driver's step format (`{"set": id, "value": ...}`, `{"click": id}`,
`{"call": "fn()"}`) is exactly the format of the fixture corpus in
`crates/bir-core/tests/sample-payloads/*.steps.json`. Every one of the 79
fixtures is therefore drivable through BOTH engines unchanged:

- `tools/official-xml/runtime.js` (cross-platform jsdom, legacy `toFixed`
  corrected): the every-commit regression harness, proven byte-identical
  to real mshta for clean captures.
- `driver/run-capture.ps1` under real mshta on Windows: the periodic
  gold-standard re-validation, per the protocol above.

A full re-validation sweep is: for each fixture, run the driver with the
fixture's steps file, collect `pre-encryption-*.xml`, LF-normalize, and
compare against `crates/bir-core/tests/mshta-oracle/` with the comparator
in `crates/bir-core/tests/mshta_oracle_test.rs`.
