# Real-mshta oracle evidence

Each `<stem>.mshta.xml` is the exact pre-encryption plaintext the official
eBIRForms package produced on real Windows mshta for the fixture of the same
name, LF-normalized (the official container bytes are CRLF in legacy-mode
forms; CRLF/LF is proven non-uniform inside the official package itself, so
byte-exactness is not a correctness criterion - the comparator in
`mshta_oracle_test.rs` compares newline-normalized records).

Captured: 2026-11-30, Windows (fleet machine), official Offline eBIRForms
Package v7.9.6.x, driven with fictitious taxpayer data only; nothing was
uploaded. Methodology and full evidence tree:
https://gist.github.com/hexuria/bf24e73ee1918cfa8c1fb3d1b4658d3b

## Known capture anomalies (harness artifacts, not official behavior)

- `1601FQ-2025Q2` `txtCurrentPage`: the capture driver incidentally navigated
  to page 2; the steps-driven state is page 1 (jsdom capture agrees).
- `1706-03152025_T123456` FMV fields: the driver failed to input the values
  (`'1.00'` for a 1.5M input). Cross-validated instead by executing the
  official form scripts with legacy-engine semantics: byte-identical to
  buwiz output (PR #814).
- `1702RT` and `1800` fixtures: the official form threw repeated
  `Out of stack space` script errors under mshta while still validating and
  saving; treat computed-field captures for these with care.
