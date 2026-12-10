# Real-mshta sweep evidence summary

Source evidence: the unlisted evidence gist linked from #814 (`hexuria/bf24e73ee1918cfa8c1fb3d1b4658d3b`), generated before this fix branch from buwiz `2cae3dbfa7dd92b4899038930bbbf4f2cfa501a8`. This file is a summary, not a copy of the capture corpus.

## Method

The Windows harness drove the official eBIRForms HTAs in real SysWOW64 mshta for 79 committed dummy fixtures across 47 production layouts / 43 form codes, captured the pre-encryption plaintext, and compared it with buwiz plaintext. It also recorded whether the official validation-success dialog appeared. The harness distinguishes exact bytes, LF/CRLF-normalized bytes, record sequence, parsed record equality, and value differences.

## Headline counts

- 79 fixture captures completed or attempted: 9 PASS, 69 DIFF, 1 BLOCKED
- exact byte equality: 9/79
- LF/CRLF-normalized byte equality: 44/79
- record sequence equality: 78/79
- exact parsed record equality: 44/79
- official validation-success dialog observed: 37/79
- recurring difference classes in the pre-fix comparison: 43 leading/trailing-whitespace-only instances, 27 cent/half-cent numeric instances, 98 other instances

## What it proved for this branch

The pre-fix official artifacts showed no leading space in non-empty `*TaxRate*` / `*RatePercent*` controls where buwiz serialized the picker cell padding with a leading space. They also showed the legacy rounding direction now proven directly by `mshta-rounding.md`: `1005.005` file output `1,005.01`, and `12345.6785` shares output `12,345.679`.

## Limits

This sweep is evidence about the pre-fix implementation, not a claim that every current `.official.xml` is a real-mshta capture. The 1601FQ `txtCurrentPage=2` capture reflects incidental harness navigation rather than the steps-driven correct page state. The 1706 capture did not drive the large FMV inputs correctly, so the committed 1706 comparison remains shim-derived. Those two limitations are why the superseding PR does not claim universal byte-for-byte equality with real-mshta artifacts.
