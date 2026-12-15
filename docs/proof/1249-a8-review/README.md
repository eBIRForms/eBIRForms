# A8 #1249 Windows review evidence — 670c7109

The baseline folder keeps the failing return-sign-in capture from `5efd373e`; the suite folders are fresh Windows runs at the in-flight edit survival fix head with mock accounts.

Build folder: `C:\Users\Administrator\targetdirs\a8-1249-round6-job\target-nsh`
App commit in the e2e reports: `670c7109`

| suite | recipes | result | report app commit |
|---|---:|---|---|
| `a8-change-propagates` | 10 | 10 pass | `670c7109` |
| `a8-both-changed-merge` | 6 | 6 pass | `670c7109` |
| `a8-second-device` | 4 | 4 pass | `670c7109` |

`validation/` holds the focused Rust, full bir-core, host tax_profile and script-suite logs for this head. The host probe `a_newer_edit_survives_the_bad_field_answer_of_the_write_it_interrupted` scripts the mock server to refuse one write after a held-open pause, edits another field in flight, and watches the edit reach the server while the refused field waits on the device with its notice; against the unfixed branch the rewrite erases the edit and the probe fails at exactly that assertion.

Only loopback mock-account evidence is included; the taxpayer numbers are the suite's synthetic fixtures.
