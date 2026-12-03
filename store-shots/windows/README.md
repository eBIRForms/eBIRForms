# Windows Store screenshot proof — issue #573

Never-merge proof-media branch. Do not open a pull request from it.

Source app: batch branch `test/linux-windows/batch-1015-1013-921-971-1011-993-919-1014-943-987-1024-994-1021-928-1042-973-1006` at `4e68b5b7ad1d273d4ef97d53c7d7fd6a90136ea1` (main `5784cf39` plus the running batch, including #1011). The Windows suite was driven once through gpui-agent with mock accounts: `python scripts/e2e windows store-shots --accounts mock --out ...`; result `14 pass` (`e2e-report.md` here). The collector copied only receipt-named screenshots and refused anything not an unscaled 1600×900 PNG.

Safety/data: the suite uses the invented `STORE DEMO TAXPAYER`, TIN `111-111-114-00000`, address `1 INVENTED ST`, RDO `040`, ZIP `1000`, and invented amounts/dates. It was run with `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, no `BIR_SFTP_LIVE`, mock accounts, and a scratch database. The suite has no send/submit step; nothing was filed or uploaded.

## Files and visual review

| File | Shows | Theme | Size | File bytes |
|---|---|---|---:|---:|
| `01-first-run.png` | first-launch mode choice: “Who will use eBIRForms on this computer?” | light | 1600×900 | 124,297 bytes |
| `02-main.png` | Home in light theme with deadline cards, next-30-days strip, open deadlines and taxpayer glance | light | 1600×900 | 153,074 bytes |
| `03-forms.png` | Form library in light theme with the filed-in-year filter and 2551Q card | light | 1600×900 | 113,673 bytes |
| `04-form.png` | 2551Q form editor, return details, with incomplete-profile guidance banners | light | 1600×900 | 190,103 bytes |
| `05-form-totals.png` | 2551Q Part II total tax payable and locked computed totals | light | 1600×900 | 205,719 bytes |
| `06-validation.png` | 2551Q validation/check state with saved indicator, guidance banners and required-field focus | light | 1600×900 | 201,256 bytes |
| `07-print.png` | print preview of the invented 2551Q page 1 | light | 1600×900 | 421,234 bytes |
| `08-calendar.png` | calendar list of 2551Q deadlines in light theme | light | 1600×900 | 154,789 bytes |
| `09-profile.png` | taxpayer profile and branch facts in light theme | light | 1600×900 | 179,064 bytes |
| `10-main-dark.png` | Home in dark theme | dark | 1600×900 | 190,513 bytes |

Every PNG above was visually reviewed. No real person, real taxpayer, real address, real email, password, sign-in code, token, certificate, production data, taskbar, or unrelated application appears. PNG chunk inspection found only `IHDR`/`IDAT`/`IEND` (no metadata/text chunks). The images show only the app window.

## Partner Center/Microsoft rule check

- Count: exactly 10 desktop screenshots, the Store's maximum for desktop.
- Format/orientation: all PNG, landscape.
- Dimensions: all exactly 1600×900, which is 16:9 and above the desktop minimum 1366×768; nothing is padded or scaled.
- File size: largest is 421,234 bytes, below both the Store's 50 MB hard limit and the 1,024 KB marketplace-image recommendation.
- Content: invented demo data only, no private/personal information, no extra marketing overlay, no unrelated OS UI.
- Themes: nine light-theme screenshots plus `10-main-dark.png` for dark.
- Lock-page still: not added. The fresh reviewer path captured here starts with sign-in/first-launch; the lock page does not change what a reviewer sees first on that path.

## Not in this branch: trailer and thumbnail

This machine reports a 1600×1200 display, so it cannot make the required true 1920×1080 trailer or 1920×1080 thumbnail. A person must retake those on a real 1920×1080 display at 100% scale, using the same invented demo taxpayer and driver-controlled walk, then review every frame before upload.
