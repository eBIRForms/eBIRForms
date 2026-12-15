# A8 #1249 Windows review evidence — c5ecb909

The baseline folder keeps the failing return-sign-in capture from `5efd373e`; the suite folders are fresh Windows runs at the absence-means-inherit / PUT-answer agreed-state / inherited-cache-refresh fix head with mock accounts.

Build folder: `C:\Users\Administrator\targetdirs\a8-1249-round2-job\target-nsh`
App commit in the e2e reports: `c5ecb909`

| suite | recipes | result | report app commit |
|---|---:|---|---|
| `a8-change-propagates` | 10 | 10 pass | `c5ecb909` |
| `a8-both-changed-merge` | 6 | 6 pass | `c5ecb909` |
| `a8-second-device` | 4 | 4 pass | `c5ecb909` |

`validation/` holds the focused Rust, full bir-core, host tax_profile and script-suite logs for this head.
Only loopback mock-account evidence is included; the taxpayer numbers are the suite's synthetic fixtures.
