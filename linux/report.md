# Linux smoke at the first-sign-in fix — proof media for #876 / #873 (issue #871)

App heads, all runs `xvfb`-backed on Linux with `GDK_BACKEND=x11 GSK_RENDERER=cairo`,
`python3 scripts/e2e linux smoke --accounts mock`, gpui-agent-cli 0.5.0, own build folder,
mock account server on 127.0.0.1:3008 only. Nothing to the production relay or the real BIR.

| recipe | main 7b426ce (post-join) | #876 alone (90861a4d) | #876+#873 merged (local a200226) |
|---|---|---|---|
| sign-in-mock-fresh | FAIL s7 `wait_until setup-solo` — the client refusal, see sign-in-before-main.png | FAIL s11 `wait_until setup-solo` — PIN steps pass, then an empty lock page, see sign-in-mid-876-alone.png | **PASS 5.2 s** — setup reached, see sign-in-after-merged-setup.png |
| setup-start | not run (sign-in blocks) | not run | pass 0.6 s |
| sign-up | not run | not run | pass 10.0 s |
| tax-year | not run | not run | pass 7.1 s |
| navigate | not run | not run | pass 1.9 s |
| open-2551q | not run | not run | pass 1.4 s |
| money-boxes | not run | not run | pass 13.1 s |
| sheet-press | not run | not run | skipped: no desktop variant on this branch (the Linux variant is unmerged PR #869) |
| delete-row | not run | not run | pass 10.2 s |
| queue-send | not run | not run | skipped: needs --allow-send |
| queue | not run | not run | FAIL eopte `target_gone: fp-election-eight_percent` — see below |
| birth-date | not run | not run | pass 6.1 s |
| sign-out | not run | not run | FAIL s10 `wait_until gate-start` — now issue #880 (not this fix's scope) |

Files: `sign-in-merged.mp4` the full merged-head run, `sign-in-merged.gif` the sign-in flow
(email, code, owner PIN, Done) cut from it.

## sign-out failure (for issue #880, owner fullstackcrabs-win-1)

- Step: s10 `wait_until gate-start --timeout-ms 20000` after pressing sign out; the app stays on Settings > Account.
- Tree line at failure: `n13602 note "A client cannot use this part. Sign in as the owner or the help desk admin."`
  beside the account row, with `settings-account-sign-out` still present — the same sentence the Windows run met.
  (tree: frame > narrow-bar "Account" > settings page, 95 named nodes, no gate-start anywhere.)
- App log: no error, no panic, no refusal logged — the log's only lines are the build banner and the runner's shutdown.

## queue failure (eopte)

Under analysis in the same session: reproduction and recipe-vs-app verdict in the second full run.
