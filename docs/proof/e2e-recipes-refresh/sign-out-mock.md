# Mock-account sign-in and sign-out

`agent-recipes/e2e/sign-out-mock.json` is the mock-only proof for issues #450, #663 and #734. It is outside `smoke.json` because it needs the planted fixture taxpayer and ends the account session; `smoke` instead uses its own mock-only sign-in boundary before first-run setup. Both suites use `--accounts mock`, which removes the bypass only while every account-server address is pinned to the loopback mock.

Run it on Windows, macOS or the iPhone Simulator with:

```sh
just e2e windows sign-out-mock --accounts mock
just e2e macos sign-out-mock --accounts mock
just e2e ios sign-out-mock --accounts mock
```

What the suite proves:

1. The runner starts `mock_account` on loopback, pins the database and sign-in files inside a per-run scratch device folder, and removes stale sign-in state before launch.
2. The suite's `plant: legacy-fixture` writes the invented fixture taxpayer into that scratch database before the app starts. No real taxpayer or production account is used.
3. `sign-in-mock` types the runner-owned `$account_a` and exactly the runner-generated `$code_1` into `gate-code-boxes`. The mock generates that deterministic first code; the value is not a password, token or production code.
4. The recipe answers first-run setup with the non-secret `setup-solo` choice. The writing help-desk PIN controls remain outside the sign-in boundary.
5. `sign-out-mock` uses Settings › Account's “Sign out of Buwiz”, not the local admin “Log out”. A successful run ends at `gate-start` inside `locked-screen`.

The older failure recorded as #608 is stale: the code box has the stable `gate-code-boxes` test id and the runner now supplies deterministic mock codes. The relevant design citation is #663, and the end-to-end coverage is #734.
