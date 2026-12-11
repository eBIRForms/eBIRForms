driver: gpui-agent-cli 0.5.0

# Proof of #716 on Linux — the candidate at e1566db7c (L2)

- commit proved: e1566db7cd45bef6c3ddd20e6906bbe2eae82a26 (proof-review/1160-candidate; 38c2153a1 plus the Windows font-names commit, which does not touch Linux)
- date: 2026-12-11
- distribution: as the parent folder's README (Ubuntu 22.04.5 LTS host, the repository's Ubuntu 24.04 build image). Note: `just nsh-shots` is a [macos] recipe in the justfile, so the real-window shots here ran the Linux way the parent folder used: `dbus-run-session -- nsh test shots/<name>.test.tsx --target linux` from the evidence folder, with the workflow's job environment exported.

## Results against the candidate

- Rust: `only_a_form_the_canvases_draw` 1 passed; `sheetdoc` 5 passed, 1 ignored (at 38c2153a1; Linux is unchanged by the top commit).
- Headless: PreviewWindow.test.tsx 14/14, print.test.tsx 6/6, SheetCanvas.test.ts 7/7 (re-run at e1566db7c). nsh-check clean.
- Real windows: nshhtml 2/2 pass. print fails LATER than at d8e2d2e27: the "page loads: 1" assertion now passes (the `-100` pictures are written only after it) — it reads 1. Both looks then die at about 14 s with the driver's words **"the host left"** (no assertion text), after the 100% shot and before the Save-as-PDF shot; deterministic across two runs. On main (b02e339ac) the same test does NOT fail there: it fails earlier, at print.test.tsx:31 `expect(preview.state()).not.toBeNull()` — "expected null not to be null" — in both looks.
- Recipes: no difference from d8e2d2e27 — p718-suite 2 pass; p716-suite fails at toolbar-and-keys step key-100 ("node 2120 cannot receive native focus"), the rest not run; p716-other-suite 2 pass.

## Folders

- `windows/` — the real-window shot tests at e1566db7c (print-* up to `-100`, the run dying before `-saved`; nshhtml-* complete).
- `windows-main/` — the same print shot test on main, for the line-31 comparison (only the first two pictures exist there).
- `recipes/` — the suites' own shots at e1566db7c, byte-for-byte copies taken live (the driver writes them inside the container's /tmp).
- the receipts are the runner's report.json of each suite, home paths scrubbed.
L4 (same day): the print shot test was run once more with WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 in the test run's environment only
  (never in the product): it passes both looks end to end — Saved appears, the PDF reads 2 pages, 595x842, name found (logs/sandbox-disabled-print-pass.txt,
  print-wide-*-saved.png and the other print-wide-* pictures in windows/). With the variable unset the host still leaves at the save press, writing nothing to stderr
  (logs/sandbox-enabled-print-hostleft.txt). In this container unshare --user fails with Operation not permitted: the WebKit sandbox cannot start its namespaces here.
L5 (same day): the p716 keys variant — Windows's commit 50e7d8569 cherry-picked, plus "linux": "p716-toolbar-windows.json" on the suite's toolbar-and-keys
  entry (branch proof-review/1160-linux-keys) — makes p716-suite pass on Linux 5 of 5, three runs in a row (just e2e check: 0 problems). The four chords
  resolved live from the app's keybinding catalog (keymap.66-69), so form guide, outline and info ran on Linux for the first time. recipes-keys/ holds the
  third run's pictures, byte-for-byte copies taken live: keys-100/120/80/fit.png differ in zoom as the button ones do, guide-*.png show the Form guide
  switch and the blue field outline on Item 17, and receipt-run1/run2.json are the suite's scrubbed reports of the first two runs.
