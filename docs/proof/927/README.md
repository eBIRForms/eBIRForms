# Proof for #927

macOS mock-account driven proof of the same-process account handoff: A signs in, creates a taxpayer and signs out; B signs in, passes owner-PIN setup, creates B's taxpayer and signs out; A returns through the owner PIN and sees A's taxpayer.

- `before-b-blocked.png`: the pre-fix driven failure; B never reached first-run setup.
- `macos/report.md` / `macos/report.json`: the recorded green run, 10 of 10 recipes passed on macOS.
- `macos/run.log`, `driven-run.log` and the per-recipe `receipt.json` files: gpui-agent receipts; PNGs are the recipe screenshots. `macos/10-account-a-data/002-s2.png` is the final proof that A returned to A's taxpayer.
- `driven-app.log`: the app log of the recorded green run. It has zero occurrences of `submission worker not started` or `read-only connection not opened`; its background-cron lines show the engine stopping at each sign-out and starting for each sign-in.
- `worker-test-red.log`: the session-level regression test failed before the fix because A's owner-ending close left the submission worker running.
- `worker-test-green.log`: the same test passes after the fix; B's own room opens and a fresh worker starts.
- `reader-test.log`: one database open keys a reader for each engine thread.
- `bir-app-api-tests.log`: `cargo test -p bir-app-api --lib`, 1285 passed, 0 failed.
- `bir-core-background-cron-tests.log`: `cargo test -p bir-core --lib background_cron`, 135 passed, 0 failed.
- `nsh-check.log`: the app's NSH typecheck/build gate passed.
- `nsh-desktop-actions-test.log`: the desktop shell regression tests passed, 6 of 6.
- `e2e-runner-tests.log`: the e2e runner script tests passed, 235 run, 0 failed.
