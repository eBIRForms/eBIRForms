driver: gpui-agent-cli 0.5.0

# PR #1236 — Form 2307 fill-save-reopen proof (macOS)

The certificate opens, every field group fills once, saves, and after leaving the page
and reopening the certificate from the Filings list every value reads back.

Suite: `form-2307` (`agent-recipes/e2e/form-2307.json`), run through `just e2e macos form-2307`
with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BIR_AUTH_BYPASS=1`, fresh scratch database.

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
  (`03-form-2307-reopen/009-payee-4.png`, `022-exp-5.png`, `040-sig-5.png`).

The video of this run (MP4 and GIF) is on branch `proof-media/1236` under `media/1236/`.

No queue or submit control exists on the page: the certificate is never filed, and the page tree
carries no filing element (asserted by the app's own tests).
