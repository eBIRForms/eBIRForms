# gate-ac67fa74 — real-app proof of the first-claim gate, macOS

The merged gate branch `origin/rehearse/1070-gate-merged` at exactly `ac67fa74` (f56b1380 + 457f09d0),
driven in the real app on macOS through gpui-agent recipes, mock accounts, no auth bypass, per the rule
that a change to who may open a room gets a real-app run before it merges.

Owner PIN 2468, locked older file's PIN 1357. Every run: sign in, owner PIN set, first-run setup never
answered, nothing saved, quit; the older file planted at the device root before relaunch (planted by a
watcher the moment the owner PIN exists, which the engine only re-reads at the next open).

One folder per row: the runner report and receipts, the per-step screenshots, the kill/sha watcher logs
where the row used one.
