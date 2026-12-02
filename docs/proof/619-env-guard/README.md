# #619 env-guard launch proof

One real launch through `just nsh-run-agent macos` on the Mac runner, with a
planted `.env` in the repository root (invented placeholder values only —
`BIR_SFTP_LIVE=1`, `BUWIZ_SERVER_URL`/`BUWIZ_ACCOUNT_URL` on an invented
invalid host, the four guard variables set to `0`, an invented database
path). `just` loaded it into the recipe environment, exactly the re-arm path
of the review.

`app-env-guard-probe.json` is the verbatim `app.env_guard` probe answer
(`gpui-agent --addr 127.0.0.1:17422 invoke app.env_guard`) from the running
app:

- `present` holds only the launch's own pins — the four guards in force plus
  the agent variables and the scratch `BIR_DATABASE_PATH`; the planted `=0`
  values never replaced them (an existing pin wins, and the skip list bars a
  later `.env` read from touching them).
- `BIR_SFTP_LIVE`, `BUWIZ_SERVER_URL` and `BUWIZ_ACCOUNT_URL` are absent even
  though the planted `.env` named all three.
- `skip` is the shared `BIR_DOTENV_SKIP` list — the pinned, live-send and
  account names plus their `SIMCTL_CHILD_` twins — proving the launch
  exported the full list into the app's environment. The probe reports the
  skip list and variable presence only; it does not by itself prove the
  app's loader read the repository `.env` — what proves the guard end to
  end is that the planted `BIR_SFTP_LIVE`, `BUWIZ_SERVER_URL` and
  `BUWIZ_ACCOUNT_URL` are absent despite the planted file.

The planted `.env` was deleted after the probe; no real secret was read or
used at any step.
