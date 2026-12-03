# Windows proof media for PR 887

`signin-before.*` is run 1 of 20 on the local reproduction merge without the fix. `signin-after.*` is run 1 of 20 on the local reproduction merge with the device-store retry. Both recipes are `sign-in-mock-fresh` with mock accounts on Windows.

Before: 20/20 passes, migration page count 0/20 on this machine. After: 20/20 passes, migration page count 0/20; no `database is locked` line in the app logs. The race is intermittent on this machine, so the deterministic proof is the unit test in the pull request.
