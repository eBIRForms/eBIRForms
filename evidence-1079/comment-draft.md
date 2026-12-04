Part of #524. After this pull request, whoever upgrades a locked older file is never again asked for
a credential they did not type at the upgrade: open it with the recovery key and the next thing you
do is choose the device PIN yourself; open it with the old PIN and that PIN is simply yours afterwards.

BEFORE is main (22606dda). AFTER is this pull request. The same invented help-desk file (admin PIN,
a written-down recovery key), the same window size, the same steps on both sides, macOS, mock
accounts on loopback, no sign-in bypass.

## Row 1 — the person no longer knows the old PIN and opens the file with the recovery key

![recovery key row](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1079/evidence-1079/row1-recovery-key-before-after.png)

- BEFORE: the upgrade completes and the data is there — but quit and open the app again and the
  lock page asks for a PIN they never had.
- AFTER: the upgrade ends at "Set a PIN for this device". They choose the device PIN, see Home with
  the moved data, and every later launch opens with that PIN.

## Row 2 — the person knows the old PIN and types it

![old PIN row](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1079/evidence-1079/row2-old-pin-before-after.png)

- BEFORE: the typed PIN opens the file and Home shows at once. But after quit and reopen, the owner
  PIN is only the first hoop: the app then asks for a TIN and PIN sign-in again before the data.
- AFTER: the typed PIN becomes the device PIN. Reopening asks that one PIN — no second sign-in —
  and Home with the moved data follows directly.

## The after path, moving

![the after path](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1079/evidence-1079/after-path.gif)

The recording is the driven run's own window captures, one per step, in order.
[after-path.mp4](https://github.com/eBIRForms/eBIRForms/blob/proof-media/1079/evidence-1079/after-path.mp4)
is the same sequence. The relaunch in these recipes is the runner's stop and start of the app.

## Proven on

The exact tree that merges (this pull request together with #1070, #1077 and #1122 on main 22606dda), mock accounts on loopback, no sign-in bypass, fresh state for every round:

- **macOS**: formatting and lints clean; the whole Rust workspace 5,244 passed, 0 failed; the scripts' tests 1,150 ran, 0 failed; 37 of 37 shell suites; all 257 screen-test files, 0 failed; eleven driven accounts-and-lock suites, three rounds each, all green (both upgrade suites above among them).
- **Linux**: formatting and lints clean; the whole Rust workspace 5,221 passed, 0 failed; the scripts' tests 1,150 ran, 0 failed; 37 of 37 shell suites; all 257 screen-test files, 0 failed; ten driven suites, three rounds each, all green.
- **Windows**: formatting and lints clean; the whole Rust workspace 5,214 passed, 0 failed; the scripts' tests 1,150 ran, 0 failed; all 257 screen-test files green (two files missed their first render once on a cold start and passed three times in a row when run again); eleven driven suites, three rounds each, all green.
- **iPhone simulator**: the smoke suite 14 of 14; ten driven suites, three rounds each, green. In the two upgrade suites the relaunch step is skipped on the phone (it has no phone recipe yet). One more suite, owner-return-handoff, stops on the phone at a tap in Settings exactly as it does on main; it is on the later list (#1121).
