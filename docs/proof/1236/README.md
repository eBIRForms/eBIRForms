driver: gpui-agent-cli 0.5.0
run date (Manila): 2026-12-12

# PR #1236 — Form 2307 fill-save-reopen proof (macOS)

The certificate opens, every field group fills once, saves, and after leaving the page
and reopening the certificate from the Filings list every value reads back.

Suite: `form-2307` (`agent-recipes/e2e/form-2307.json`), run through `just e2e macos form-2307`
with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BIR_AUTH_BYPASS=1`, fresh scratch database,
`app_commit: 782d1f62` (the branch head after the merge of main `17589d110`).

- Recipes (3 pass): `form-2307-open` (185 ms), `form-2307-fill` (35428 ms), `form-2307-reopen` (10470 ms).

## Recipes (3 pass)

- `form-2307-open` — the app starts, a profile saves, and form 2307 opens through the data plane.
- `form-2307-fill` — the page fills through the window plane: payee TIN segments, branch code, name,
  registered address, ZIP, foreign address; one expanded-withholding row and one business-tax row,
  each typed into its schedule drawer (`fp-table-…-add` / `…-done`); both signatory blocks. Every
  press targets an element the app's tree names.
- `form-2307-reopen` — the page is left for Filings, the certificate row (`return-1`) opens again,
  and every typed value is asserted, money and TINs in their displayed formats (`1,000.00`,
  `111-222-333`).

## Evidence

- `macos/report.md`, `macos/report.json` — the runner's report of the recorded run.
- `macos/01-form-2307-open/receipt.json` … `macos/03-form-2307-reopen/receipt.json` — gpui-agent receipts.
- Screenshots: the payee group (`02-form-2307-fill/007-payee-name.png`), the expanded row drawer
  (`013-exp-drawer.png`), the business row done (`028-bus-done.png`), and the reopen assertions
  (`03-form-2307-reopen/slice-2-shots/009-payee-4.png`, `022-exp-5.png`, `040-sig-5.png`; the reopen
  recipe now runs in two slices, receipts under `slice-1`/`slice-2`).

The video on branch `proof-media/1236` under `media/1236/` is the earlier pre-review run; this
rerun's evidence is the report, receipts and screenshots above.

No queue or submit control exists on the page: the certificate is never filed, and the page tree
carries no filing element. Print is hidden too until the certificate's frozen sheet lands; with no
sheet the button could only error. The app's own tests assert all three absences.

## Linux

run date (Manila): 2026-12-12

Suite: `form-2307` (`agent-recipes/e2e/form-2307.json`), run through `just e2e linux form-2307`
with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BIR_AUTH_BYPASS=1`, fresh scratch
database, `app_commit: 63e950c3`.

- Recipes (3 pass): `form-2307-open` (186 ms), `form-2307-fill` (28927 ms), `form-2307-reopen` (8240 ms).
- `linux/report.md`, `linux/report.json` — the runner's report of the recorded run.
- `linux/01-form-2307-open/receipt.json` … `linux/03-form-2307-reopen/receipt.json` — gpui-agent receipts.
- Screenshots: payee group (`linux/02-form-2307-fill/007-payee-name.png`), expanded row drawer
  (`linux/02-form-2307-fill/013-exp-drawer.png`), business row done (`linux/02-form-2307-fill/028-bus-done.png`),
  and signatory reopen assertions (`linux/03-form-2307-reopen/040-sig-5.png`).

run date (Manila): 2026-12-12

## Windows

run date (Manila): 2026-12-12

driver: gpui-agent-cli 0.5.0

App c34cba05 (the head fetched for this run). `just e2e windows form-2307` on Windows Server 2022 with the pinned kit: **3/3 pass** — form-2307-open 189 ms, form-2307-fill 30679 ms, form-2307-reopen 10596 ms. Every value group types once, the autosaved draft reopens from Filings, and the reopen step reads each value back in its displayed format (1,000.00 totals, 111-222-333 payor TIN).

Evidence: `windows/report.md` + `windows/report.json` + per-recipe receipts and screenshots under `windows/01-form-2307-open`, `windows/02-form-2307-fill`, `windows/03-form-2307-reopen` (machine paths scrubbed to `%USERPROFILE%`).

run date (Manila): 2026-12-12
