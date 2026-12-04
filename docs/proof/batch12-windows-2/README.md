# batch12-windows-2 — Windows proof, part 2 of 2

Tree: `origin/rehearse/batch12-pre2` = b64af2d3d639b502124671b6d1462bc6ceaf17ae
(tree bcacf26183c85c052eb872d767eb69d19efe96e5, verified before build).
Real main + #1070 + #1077 + #1122 + #1079. Driven with mock accounts, no auth bypass.

## Driven suites, three rounds each, fresh state per round — all green

| suite | round 1 | round 2 | round 3 |
|---|---|---|---|
| client-handoff | 10 pass | 10 pass | 10 pass |
| lock-forgot-mock | 3 pass | 3 pass | 3 pass |
| lock-no-biometric | 2 pass | 2 pass | 2 pass |
| lock-close-reopen-mock | 2 pass | 2 pass | 2 pass |
| lock-minimize-mock | 1 pass, 1 skipped | 1 pass, 1 skipped | 1 pass, 1 skipped |
| lock-quit-reopen-mock | 2 pass | 2 pass | 2 pass |

lock-minimize-mock's skip: the lock-minimize recipe itself has no windows variant in its
suite file (macOS-only negative proof); the sign-in half runs and passes. Tree-independent.

Run folders 184005..185605 = rounds in order (round 1: 184005, 184728, 184856, 184921,
184945, 185009; round 2: 185043..185306; round 3: 185337..185605).

## By-hand row (locked help-desk fixture, PIN 1357) — green

- unlock 1357: Home (run 190143, recipes legacy-unlock-sign-in + legacy-unlock-one-pin pass)
- X close button > "Close eBIRForms?" dialog > Hide to tray: window hides, process alive;
  behind the dialog the window had already relocked to the PIN page.
  Screenshots: tray-1-close-dialog-hide-to-tray.png
- tray icon reopen: the owner PIN page (Unlock eBIRForms, PIN cells, Forgot PIN,
  Not you? Sign out, Client sign-in). Screenshot: tray-2-reopened-to-owner-pin-page.png
- quit and relaunch: owner PIN page first, never the Sign in page; 1357: Home as
  Help desk admin; Settings > Security opens; a taxpayer added end-to-end
  (TIN 55511122300000, invented, passes the official check digit).
  Run 190930: 4 pass (byhand-tail 11.9 s incl. relaunch; byhand-add-taxpayer 6.3 s).

## Row 3 — client sign-in around the lock (new on this tree) — green, run 192350: 7 pass

Part 1: at Home, lock (Hide to tray, reopen): the owner PIN page. "Client sign-in":
the sign-in page. "Back to owner PIN", type 1357: Home at once, the same session,
no Sign in page (assert sign-in absent passes).
Part 2: lock again (ctrl-l), open the client sign-in page, then Hide to tray and reopen
with the client page up: the owner PIN page alone — the sign-in page is gone
(assert sign-in absent passes).

Runs 191342/191624/191638/192010 are the recipe-authoring iterations (harness-side fixes:
activate flag on the focused-scope reopen binding, focused scope for ctrl-l); 192350 is
the final green run. No app failure was seen in any iteration: every app-facing step that
ran, passed.

## Tray proof detail

The close dialog reads: "Hide to tray keeps sending your queued returns and reminders.
Quit stops everything." The hide relocks the owner room before hiding; reopening from the
tray restores the window to the owner PIN page.
