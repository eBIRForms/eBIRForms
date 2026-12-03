# Issue #986 proof

The macOS run is the loopback-only `527-server-ended-gate` suite with mock accounts and a runner-started loopback mock relay. No production account server, relay, or BIR endpoint is used.

- `red-report.*` / `red-jobs-no-gate.png`: before the idle-validation change, the Jobs page stayed open for the recipe's 90-second no-click bound after the mock account server ended the session. The run failed at `gate-over-jobs`; the mock relay accepted zero submissions.
- `green-report.*`, `jobs-queued-before.png`, `gate-over-jobs-after.png`, `gate-flow.gif`: with the change, the gate is visible over the open Jobs page 23.526 seconds after the server-side end, with no click. The mock relay accepted zero submissions.

The receipts are the runner's redacted step receipts; report JSON carries `mock_relay_submissions`.
