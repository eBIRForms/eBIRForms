# A8 #1249 Windows review evidence — 3277a8838

The suite folders are fresh Windows runs at the bounded re-review fix head with mock accounts. `origin/main` `be097c221` is merged as `2e293f685`; the tested app commit is `3277a883`.

Build folder setting: `%USERPROFILE%\BuwizNsh\target-a8-b-final`

| suite | recipes | result | report app commit |
|---|---:|---|---|
| `a8-change-propagates` | 10 | 10 pass | `3277a883` |
| `a8-both-changed-merge` | 6 | 6 pass | `3277a883` |
| `a8-second-device` | 4 | 4 pass | `3277a883` |

The first `a8-both-changed-merge` attempt hit the driver's stale numeric-node refusal immediately after the viewport resize although the semantic button was visible; the unchanged suite was rerun once and the passing evidence folder is the one here.

`validation/` holds the focused Rust, host, static and script-suite logs plus the three runner logs. Only loopback mock-account evidence is included; the taxpayer numbers are the suite's synthetic fixtures.
