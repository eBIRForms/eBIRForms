# #1067 Windows driven proof media (never merge)

Windows 11, gpui-agent driven, mock loopback accounts, scratch data, dry-run transport. Part 1 at `62e82f8b` (main 26455b3b + #1040 at 5cd454f9), part 2 at `05b298d7` (`rehearse/1070-on-1040b`).

## Part 1: the plain path

- `plain-unlock-page.png`: the legacy-unlock page of the older locked install.
- `plain-first-error.png`: the first wrong PIN refused.
- `plain-retry-wait.png`: after six wrong tries: "Too many wrong tries. Try again in 1 minutes."
- `plain-final-home.png`: the correct PIN after the wait opens the data: both fixture taxpayers, the 0619E draft, "Restored 4 items."
- `win1067-legacy-plain.mp4`: full desktop recording of the driven run (210 s).

## Part 2: the kill rows

- `zip-receipt.json`: harness receipt of the zip cut.
- `room-receipt.json`: harness receipt of the room cut.
- `settings-receipt.json`: harness receipt of the settings cut.

## #524 box 3 probe

- `probe-computer-1-page.png` / `probe-computer-2-after-click.png`: the legacy-unlock page before and after clicking "Use this computer's login" without Windows Hello set up.
