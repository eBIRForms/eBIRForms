# Proof for #783

The iPhone smoke (`just e2e ios smoke --allow-send --record`, iPhone 17 Pro simulator, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`, scratch database removed by the runner) passes open-2551q at this branch's head.

- [new-return-list.png](new-return-list.png) — the New Return list open on the phone after the tap on `nb-new` (step s2 of open-2551q), `new-return-2551Q` present.
- [open-2551q-receipt.json](open-2551q-receipt.json) — the passing step log of the recipe.
- [smoke-report.md](smoke-report.md) — the suite's report: setup-start, sign-up, tax-year, navigate, open-2551q and money-boxes pass; delete-row and sign-out are the suite's documented known gaps, queue and queue-send need a host listing `system.keyboard_hide` (both documented in docs/proof/E2E.md), sheet-press has no phone variant. birth-date fails at s1 occluded by the row-drawer sheet delete-row's documented phone gap leaves open — the same cascade on any branch once that gap is reached, outside this issue.

## What was wrong

`nb-new` was never broken: it is the phone's real entry point to New Return and it fired — the failure recording shows the toast "No forms for 2026 yet. Choose them under Forms first." The year existed but had no forms: in the tax-year recipe the tap on `tp-form-2551Q` landed on the software keyboard the forms search had raised over the whole list, so the save wrote "0 added, 0 removed" while the recipe's waits all passed. The recipe now filters with the Quarterly frequency chip instead of typing (no keyboard is ever raised), and its last step proves the save stuck: after editing closes, the forms list shows only the year's forms, so `wait_until tp-form-2551Q` fails honestly when nothing was selected.
