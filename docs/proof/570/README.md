# iPhone store-shot forms setup proof

The failing iPhone run reached the form library with `Filed in 2026 (0)`, so the delivered New-return click was correctly refused: 2551Q had not been saved as a form for the year.

The recipe is the fault, not the app. Five targeted iPhone passes reached and opened the 2551Q new-return sheet; the full iPhone suite then passed 14/14 in both light and dark appearances. It typed the forms search and then waited only for `tp-form-2551Q` to exist. That row already exists in the unfiltered list, so the wait did not prove that filtering had applied; it also did not prove that the checkbox was checked before pressing Save. The recipe now waits for a non-matching row to leave the filtered list and waits for `tp-form-2551Q` to be checked before saving.

- `receipt-before.json`: the failing evidence receipt from `proof-media/570-ios`
- `before-library.png`: the failing run's library state (`Filed in 2026 (0)`)
- `receipt-tax-year-light.json`: forms setup with the filter and checked-state waits, light appearance
- `receipt-library-light.json` / `after-library-light.png`: fixed run, light appearance
- `receipt-tax-year-dark.json`: forms setup with the filter and checked-state waits, dark appearance
- `receipt-library-dark.json` / `after-library-dark.png`: fixed run, dark appearance
- `report-light.md` / `report-dark.md`: full fixed suite reports
