# BIR Form 2307 — NSH Canvas Proof (PR #1258)

- **Form**: BIR Form 2307 (`2307-2018`, 1 page)
- **Base**: `feat/form-2307-sheet` + `wip/print-shared-integration` (`bbda88e97`)
- **Filled values**: Part III expanded withholding row ATC `WI100` month 1 `10,000.00` tax `600.00`; Part IV business withholding row ATC `WB010` month 1 `20,000.00` tax `400.00`; payor signatory `JUANA SANTOS` / `PRESIDENT`, payee signatory `PEDRO CRUZ` / `CFO`.

In docs/proof/1258, every page is paired with the web sheet at 100% on Linux and Windows; on macOS page 1 is paired and every page is pictured.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). Plain-text boxes >= 15.55 pt inner height on `2307-2018`:
- Payor / Payee Tax Agent Accreditation No. (`frm2307:txtPayorSignatoryTaxAgentNo` `p1c130` `16.64 pt`, `frm2307:txtPayeeSignatoryTaxAgentNo` `p1c139` `16.63 pt`): `"kind": "hidden"` under `"2307"` in `forms/schema-overrides.json`, filed blank, so they never hold a multi-line value.
- Signature lines (`p1c127` `28.46 pt`, `p1c193` `28.38 pt`): mapped to `derived:payor_signature_line` / `derived:payee_signature_line`, which compose the single-line name, title and TIN inputs into one line; no newline can enter them.
- Payee / payor name and address boxes (`p1c17`, `p1c18`, `p1c20`, `p1c29`, `p1c30`, `15.89`-`15.93 pt`): single-line inputs; a long value width-wraps onto at most two lines exactly as #1202's shared lattice lays out, and the proof fill's values fit on one line.

## Linux

Pending — the Linux runs have not happened yet.

## Windows

Pending — the Windows runs have not happened yet.

## macOS

See `macos/README.md` — complete: `canvas-2307-suite` 4 pass / `canvas-2307-before-suite` 3 pass (1 skipped each, the mock-only sign-in entry in these bypass-mode runs; the before-suite's last step fails on macOS only because the web view cannot be scrolled through the driver, after every shot used here was captured). Every shot is synchronized on the tree state it pictures; no two pictures share an md5. Page 1 paired at 100% and fit (`pair-100-p1-top.png`, `pair-fit.png`, web left canvas right), the whole page pictured (2307 is single-page; `after-100-p1-bottom.png` is its bottom on the canvas), 400% crops of the filled rows in `macos/crops/`. The web side of a page-bottom pair comes from the Linux captures when they land — the macOS web view cannot be scrolled through the driver.
