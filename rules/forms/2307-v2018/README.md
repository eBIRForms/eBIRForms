# Form 2307 (January 2018, ENCS) rules corpus

This package is hand-authored from the official BIR Form 2307 January 2018
(ENCS) PDF (see `crates/bir-core/tests/official-source/2307-2018-source.json`
for the URL and sha256). Form 2307 is not part of the official eBIRForms
package, so there is no runtime control inventory, no extracted calculations
and no filing workflow: the certificate is handed to the payee and is never
filed with the BIR. What the form states — the per-row totals and the section
totals of Part III — is implemented in the typed model's `recompute`.
