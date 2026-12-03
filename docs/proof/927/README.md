# Proof for #927

macOS mock-account driven proof of the same-process account handoff on the merged tree: A signs in, creates a taxpayer and signs out; B signs in, passes owner-PIN setup, creates B's taxpayer and signs out; A returns through the owner PIN and sees A's taxpayer.

- `before-b-blocked.png`: the pre-fix driven failure after B typed its owner PIN; B returned to the gate instead of reaching first-run setup.
- `macos-first/report.md` / `macos-first/report.json`: the first consecutive green run on the merged tree, 10 of 10 recipes passed on macOS.
- `macos-second/report.md` / `macos-second/report.json`: the second consecutive green run on the merged tree, 10 of 10 recipes passed on macOS.
- The per-recipe `receipt.json` files and PNGs in both run folders are the gpui-agent receipts and screenshots. `macos-second/10-account-a-data/002-s2.png` is the final proof that A returned to A's taxpayer.
- Targeted regression evidence: before the worker-in-close fix, the session-level liveness test failed at `B's commit in the owner-close gap started a worker`; after the fix, that test and the surrounding worker regression tests pass.

The instrumented green run's background-cron lines show the engine stopping at each owner-ending close and starting for each sign-in:

```text
2026-12-03T05:43:19.979238Z  INFO bir_core::background_cron: Background cron engine started
2026-12-03T05:43:33.580093Z  INFO bir_core::background_cron: Background cron engine stopped
2026-12-03T05:43:36.011477Z  INFO bir_core::background_cron: Background cron engine started
```

That green run has zero occurrences of `submission worker not started` or `read-only connection not opened`.
