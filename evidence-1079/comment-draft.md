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

PLATFORMS: (text from the conductor)
