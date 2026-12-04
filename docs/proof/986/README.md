# Issue #986 proof

The runs are the loopback-only `527-server-ended-gate` and `527-server-ended-positive` suites with mock accounts and a runner-started loopback mock relay. No production account server, relay, or BIR endpoint is used.

- `red-report.*` / `red-jobs-no-gate.png`: before the idle-validation change, the Jobs page stayed open for the recipe's 90-second no-click bound after the mock account server ended the session. The run failed at `gate-over-jobs`; the mock relay accepted zero submissions.
- `positive-report.*`: the positive control. While the session is valid, the same relay accepts the queued send once (`mock_relay_submissions: 1`), so zero in the negative proof is meaningful.
- `green-report.*`, `jobs-queued-before.png`, `gate-over-jobs-after.png`, `gate-flow.gif`: on macOS with the change, the gate is visible over the open Jobs page 33.416 seconds after the server-side end, with no click. The mock relay accepted zero submissions.
- `ios-report.*`, `ios-jobs-queued-before.png`, `ios-gate-over-jobs-after.png`: the iPhone simulator proof. All 12 recipes pass; the shared shell notice consumes the server-ended close and the gate appears over Jobs 18.100 seconds after the server-side end, with no click. The mock relay accepted zero submissions.

The receipts are the runner's redacted step receipts; report JSON carries `mock_relay_submissions`.
