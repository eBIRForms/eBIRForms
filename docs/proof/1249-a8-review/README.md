# A8 #1249 Windows review evidence — 8d71c5960

The baseline folder keeps the failing return-sign-in capture from `5efd373e`; the suite folders are fresh Windows runs at the fixed head with mock accounts.

Build folder: `%USERPROFILE%\BuwizNsh\target-a8-review-fix`
App commit in the e2e reports: `8d71c596`

| suite | recipes | result | report app commit |
|---|---:|---|---|
| `a8-change-propagates` | 10 | 10 pass | `8d71c596` |
| `a8-both-changed-merge` | 6 | 6 pass | `8d71c596` |
| `a8-second-device` | 4 | 4 pass | `8d71c596` |

`validation/` holds the focused Rust/schema/script-test logs for the review fixes.
Only loopback mock-account evidence is included; the taxpayer numbers are the suite's synthetic fixtures.
