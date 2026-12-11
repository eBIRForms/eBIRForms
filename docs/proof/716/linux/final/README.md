driver: gpui-agent-cli 0.5.0
commit proved 0a786087d068b9d067e05443fd4c73ceea8b71de
date 2026-12-11
distribution: Ubuntu 24.04 container (buwiz-nsh-2404) on an Ubuntu 22.04 host, dbus-run-session, Xvfb-free; the same environment as the e1566db proof.

just e2e linux p718-suite: 2 pass (setup-2551q, proof).
just e2e linux p716-suite: 5 pass (setup-2551q, toolbar-and-keys, form-guide, outline, info); the four preview key chords resolved live from the app's keybinding catalog (keymap.66-69).
just e2e linux p716-other-suite: 2 pass (setup-other-form, other-form).

The receipts are the runner's report.json of each run, home paths scrubbed. The pictures are byte-for-byte copies taken live
from the container, named per suite: p718-* the HTML preview shots, p716-* the canvas toolbar, keys, form guide and outline
shots, other-form-* the 1701Q drawn-sheet preview. Checks before the runs: 0 problems in all three suites.
