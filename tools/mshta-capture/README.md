# mshta captures: how the oracle store was made

The real-mshta captures in `crates/bir-core/tests/mshta-oracle/` were
produced by two throwaway harnesses, neither of which is shipped in this
repository:

1. The 2026-11-30 all-forms sweep harness (recovered from the sweep
   evidence gist), a Python driver that copies the official Offline
   eBIRForms Package (BIRForms.exe sha256
   b02be415704875d890e9d8b197ab46cf2d1554de5d0ed1b9a4887c312297346e),
   injects a replay/capture script into a copied form HTA, drives the
   fixture steps in real SysWOW64 mshta, and saves the exact
   pre-encryption plaintext via a logging Encrypt.exe wrapper.
2. The 2026-12-01 re-capture batches on Windows Server 2022 build
   20348.5622 (mshta.exe 11.00.20348.1), same method with a corrected
   driver (radios checked by `checked`+events, no `change` on buttons)
   and legacy-DOM probe driving for fixtures whose jsdom-authored steps
   use web APIs that cannot exist in legacy mshta (see
   `crates/bir-core/tests/mshta-oracle/PROVENANCE.md`).

Fictitious taxpayer data only; nothing was ever submitted or uploaded.

## A capture driver is NOT shipped yet

A reusable capture driver (`driver/`) was drafted for this directory and
removed before merge: its network safety was reviewed and found unproven
(stubs placed after an early return were dead code; the isolation probe
ran after the proxy change, so it could not fail; a no-output probe
failed open; settings were not restored). Do not re-add a capture driver
until it satisfies the "Done-when" list in the tracking issue #832.

## The rule for any future capture

Any future capture harness must prove its network block BEFORE any
capture, and the proof probe must run BEFORE the harness itself makes
any proxy/hosts/firewall change: attempt a real fetch through every
HTTP stack mshta can use (native XMLHttpRequest/WinINET,
MSXML2.XMLHTTP, MSXML2.ServerXMLHTTP, WinHttp.WinHttpRequest), treat no
probe output as failure (fail closed), and never enable Windows
Firewall profiles (per-program rules are inert while profiles are
disabled - verified on the capture machine).
