# Lock-return rows on ff946410 (Linux, gpui-agent, mock accounts, no auth bypass)
The real lock = the logind Session.Lock signal on a private system bus (same harness as drive-linux-lock.sh:
XDG_SESSION_ID=e2elock + DBUS_SYSTEM_BUS_ADDRESS passed into the container).

## ROW A — old-file PIN page up when the app really locks
Setup per run: owner PIN 2468, empty room (setup unanswered), LOCKED fixture; relaunch, 2468, legacy-unlock page up.

### (a) logind Lock signal
- After the signal: the LEGACY-UNLOCK PAGE STAYS IN FRONT (the bug: the owner PIN page does not come back).
- Typing 1357 on the stale page: NOTHING — no sentence, no error, the page just sits (the static
  "This older data is locked." / support line are the only texts; the input is dead).
- Quit + relaunch: the OWNER PIN PAGE comes first. (Correct again after relaunch.)

### (b) Lock menu / Ctrl+L on that page
- The chrome has only locked-menu; pressing it shows NO Lock entry (no menu-lock id anywhere on the legacy page).
- So: no Lock action is offered on the old-file page. (Ctrl+L untested — my keybinding invocation syntax was wrong;
  moot since nothing offers the action in the UI.)

### (c) close to tray
- No close/tray affordance exists in the tree (only title-bar + locked-menu): Linux-in-container has no tray here.
- The no-lock control of the same drive: without any lock signal, 1357 on the legacy page merges normally -> home
  (proves the dead input in (a) is the lock's doing, not the page's).

## ROW B — the migration offer up when the app really locks (room holds one taxpayer, UNLOCKED file)
After the signal: the OFFER STAYS IN FRONT (the bug reproduced). One click per fresh run:
- "Not now": the OWNER PIN PAGE replaces the offer — NOT Home. No navigation past the lock, file still at root.
- "No": same — owner PIN page, file still at root.
- "Add them to this account": NOTHING happens — the offer just stays up (silent refusal); no merge, file still at root.
- No path opened Home or merged anything without 2468. All three dead-end or bounce to the owner lock.
