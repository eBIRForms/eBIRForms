# Windows proof: rehearse/batch12-pre4

Commit `db379a4943055ecec02d28b38c1d4497759d6f02`; tree `4cddc387cdd4e97a621dba453d2a764dac1df403`.
Built and driven on Windows with mock accounts, no authentication bypass, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`.

## Private recovery-key rows

All passed:

- recovery-key upgrade reaches `Set a PIN for this device`
- Hide to tray and reopen stays `Set a PIN`
- Alt+F4 then cancel stays `Set a PIN`
- choosing the new PIN reaches Home with moved fixture data
- quit/reopen shows the owner PIN page
- old admin PIN `1357` is refused with a visible `Wrong PIN` line
- new PIN reaches Home/admin picker directly, with no second sign-in

Pictures are in `winhd2-pre4-after`; the recovery key page is not captured.

## Kill rows most at risk

Both passed once each on the 100 MB locked fixture:

- `stable` finish-window kill: relaunch completed the move itself and reached Set PIN
- `early` copy-window kill: legacy page returned; the same recovery key was accepted again and reached Set PIN

No backup-verification refusal or migration `Try again` page appeared.

## Screen shard and nsh check

Shard inputs were `SHARD=0`, `SHARDS=4`, `RUNNER_OS=Windows`, no screen filter. The complete 257-file input cuts shard 0 to `lib/chrome_gate.test.ts` because the lead shard is seeded with the Windows lead cost of 2315 seconds. The runner summary was `shard 0 of 4 ran 1 test files; failed 0`; the file ran 5 tests, 5 passed and 0 failed. `nsh check -v` passed.

## Driven lock suites

Fresh state per round, mock accounts, no bypass; all valid warmed rounds passed:

- `lock-close-reopen-mock`: 3/3
- `lock-minimize-mock`: 3/3
- `lock-quit-reopen-mock`: 3/3

The first three pre-warm close/reopen attempts were harness compile/launch timeouts and are excluded; they were not product failures and are not counted as rounds.

## Legacy suites added later

Both third relaunch recipes resolve to their Windows files: `legacy-unlock-relaunch-admin-windows.json` and `legacy-v020-relaunch-admin-windows.json`.

- `legacy-unlock-one-pin`: 3/3 passed
- `legacy-v020-lock`: 3/3 passed
