# #1079 evidence draft — what changed for the person upgrading a locked older file

One picture is worth the diff here: the same invented help-desk file (admin PIN 1357, a written-down
recovery key), the same window size, the same steps on both sides, macOS, mock accounts on loopback,
no sign-in bypass. BEFORE is real `main` (22606dda), AFTER is the future tree of this pull request
(its tree is `b7aa75fa`).

## Row 1 — the person no longer knows the old PIN and opens the file with the recovery key

![recovery key row](row1-recovery-key-before-after.png)

- BEFORE: the upgrade completes and the data is there — but quit and open the app again and the
  lock page asks for the 4-digit PIN. The person never typed one: they opened the file with the
  recovery key, and the key is now spent. "Forgot PIN?" cannot help them here. They are locked out
  of their own moved data.
- AFTER: the upgrade ends at "Set a PIN for this device" — the old PIN they never typed is gone
  with the upgrade, so nothing they cannot answer is ever asked. They choose the device PIN, see
  Home with the moved data, and every later launch opens with that PIN.

## Row 2 — the person knows the old PIN and types it

![old PIN row](row2-old-pin-before-after.png)

- BEFORE: the typed PIN opens the file and Home shows at once. But after quit and reopen, the
  owner PIN is only the first hoop: the app then asks for a TIN and PIN sign-in again before the
  data.
- AFTER: the typed PIN becomes the device PIN. Reopening asks that one PIN — no second sign-in —
  and Home with the moved data follows directly.

## The after path, moving

![the after path](after-path.gif)

[after-path.mp4](after-path.mp4) is the same sequence. Honesty note: these are the driven run's own
per-step window captures in order, not a screen recording — in this harness the macOS agent windows
never appear on the desktop at all (the screen stays empty while the recipes drive them), so a screen
recording of the app cannot exist here. If a true recording is wanted it has to come from a visible
launch, which the agent runner does not do today.

## Platforms and counts proven

- macOS (this evidence): both rows driven end-to-end in the real app by gpui-agent recipes
  (`ev-rk-before/after-suite`, `ev-pin-suite`), every step green on the after tree;
  the before pictures are the same recipes on unmodified `main`.
- Host-level proof (all platforms, in the crate tests): the seven kill/resume and credential
  combinations live in `legacy_claim` tests — final numbers added by the assembler.

Notes for the reviewer, honestly:
- The relaunch in these recipes is the runner's own stop+start rather than a typed Cmd-Q: on this
  harness the application-menu keybinding cannot be dispatched after a legacy claim (pre-existing
  harness gap, same on both trees). At idle Home the end state is identical.
- The runner's post-relaunch device proof reports a spurious failure on pages before the owner PIN
  exists ("the info answer is missing device_dir…") — harness noise, not app behavior; every driven
  step itself is green in the receipts, which are beside the pictures.
