# Microsoft Store screenshot proof (issue #573)

These are the ten Microsoft Store screenshots retaken on Windows by the `store-shots` gpui-agent recipe suite at eBIRForms/eBIRForms PR #1011, commit `1d20f86d`.

- Every PNG is an unscaled **1600×900** application client capture: exact 16:9 and above the Store's 1366×768 desktop minimum. Nothing was padded or scaled.
- The account server was the runner's loopback mock. The taxpayer is invented (`STORE DEMO TAXPAYER`, TIN `111-111-114-00000`, invented address and values only). No real TIN or personal data was used.
- The app ran with `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1` and `BIR_SFTP_DRY_RUN=1`; `BIR_AUTH_BYPASS` was unset because mock mode pins sign-in to loopback. Nothing was queued, sent, submitted or uploaded to the Store.
- No synthetic OS input was used. gpui-agent drove the app; the print-preview capture uses the targeted-window support pinned by the PR.

Exact command:

```text
just e2e windows store-shots --accounts mock --out <evidence>
python scripts/store_shots_collect.py <evidence> <output>
```

Result: **14/14 recipes passed**. Collector result: **10/10 PNGs exactly 1600×900**.

## Recipe table

| # | recipe | result | ms | failing step | error / note |
| 1 | store-01-signin | pass | 4427 |
| 2 | store-01-setup | pass | 950 |
| 3 | sign-up | pass | 6692 |
| 4 | tax-year | pass | 3723 |
| 5 | store-02-main | pass | 829 |
| 6 | store-03-forms | pass | 4847 |
| 7 | store-04-form | pass | 346 |
| 8 | money-boxes | pass | 16228 |
| 9 | store-06-validation | pass | 6941 |
| 10 | store-05-form-totals | pass | 14152 |
| 11 | store-07-print | pass | 8505 |
| 12 | store-08-calendar | pass | 752 |
| 13 | store-09-profile | pass | 1177 |
| 14 | store-10-main-dark | pass | 2381 |

## Files and hashes

| file | size | SHA-256 |
|---|---:|---|
| `01-first-run.png` | 1600×900 | `fc64a8fc013a31846053caaa2866e2047eabf6219dc56f7bf12a66129961e1c8` |
| `02-main.png` | 1600×900 | `6e366653010dc4f644eda9589aec3880bc242e7e04c873571538c78508c2fba3` |
| `03-forms.png` | 1600×900 | `6351ba89c0edafa75e60e92c678a0b89fa1b9067572a18109b86a981947e2070` |
| `04-form.png` | 1600×900 | `7325af268580de4e0be05f9a66577cde55fd7bd69401d244aee0063697cb2f9b` |
| `05-form-totals.png` | 1600×900 | `c120ab8652ffbb128b833093242fbd5cdae3aa9689ebc95984b6c2023bf8ae15` |
| `06-validation.png` | 1600×900 | `66d1a0fe0b312e0c6a6aa8d284cd994e81737c4a600fe1dd99c1b36466f85d1e` |
| `07-print.png` | 1600×900 | `52c07d43c606aa5f165029b79805b1b0c910b1abc775ee80c2d489bb46bb400a` |
| `08-calendar.png` | 1600×900 | `871d7530c26dbeaa7c933c9e458b4b506537e5cfdc38d9ab9ffe3be2a98d574c` |
| `09-profile.png` | 1600×900 | `351764bdbb384297d3863d6914673a3fc43da45b77850ae3fd59561c0d4ce30e` |
| `10-main-dark.png` | 1600×900 | `567497aec03d5e90817656ce9d5a135a8cdd4656bf06cad4f7a05a0d0669b6d5` |

`contact-sheet.png` is only a review contact sheet made from the ten PNGs; the Store assets are the ten individually named PNGs.

## What each screenshot shows

1. `01-first-run.png` — the 1.0.0 first-launch choice of who uses eBIRForms on the computer.
2. `02-main.png` — the main home page after the invented taxpayer is set up.
3. `03-forms.png` — the form library.
4. `04-form.png` — BIR Form 2551Q open with invented values.
5. `05-form-totals.png` — the filled form after entering the invented money amounts and totals.
6. `06-validation.png` — validation results for the invented form data.
7. `07-print.png` — the print preview of the filled 2551Q sheet.
8. `08-calendar.png` — the filing calendar.
9. `09-profile.png` — the invented taxpayer profile.
10. `10-main-dark.png` — the main page in dark mode.

## What a person must still record manually

Trailer: on a machine really set to 1920×1080 at 100% scale, record the app maximized through the same walk from the first page to the print preview. Use the same invented mock taxpayer and values, encode H.264 at 1920×1080 and 30 fps, trim it to open on the app already maximized, and look at every frame before use. Do not type a real credential, press Queue/Send/Submit, use real personal data, or upload anything to the Store.

Thumbnail: capture one representative 1920×1080 PNG on that same 100%-scale machine, using only invented data, and inspect the final frame before use.
