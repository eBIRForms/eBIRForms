# gate-ac67fa74 — the six-plus-two rows, on-screen text per step

Real app on macOS, gpui-agent recipes, mock accounts, no auth bypass, exact ac67fa74.
Owner PIN 2468; locked older file's PIN 1357. "setup page" = "Who will use eBIRForms on this computer?";
"owner page" = "Unlock eBIRForms" with PIN cells; "old-file page" = "This older data is locked."

## Row 1 — the door, closed — PASS (evidence row1/, 2/2 green)
- launch: owner page first; no old-file page, no frame (asserted absent).
- 1357 on the owner page: refused — "Wrong PIN." under the cells, page stays.
- 2468: the old-file page appears ("This older data is locked. Open it with its old PIN, authenticator
  code or recovery key. Not mine leaves it exactly where it is and opens an empty room.").
- 1357 on the old-file page: Home with the older taxpayers listed (both "Legacy Fixture Taxpayer" rows).

## Row 2 — the real upgrade, unchanged — PASS with one observation (row2/)
- no owner PIN yet, locked file: the old-file page first; 1357: straight to Home, no owner page anywhere.
- quit, launch: the owner PIN page first; 1357 opens it (adopted) — the owner page dismisses.
- OBSERVATION: after the relaunch unlock the app asks the helpdesk taxpayer sign-in ("Sign in — Enter your
  TIN and your PIN"), although first entry went straight to Home without it. The runner cannot verify the
  device layout while that page is up, so the tail recipe reads red in the harness; every evidence step is
  green and the screenshots are in row2/. Harness limitation, not app behavior.

## Row 3 — the silent claim — FAILS in the real app (reported at once on 2026-12-04)
- launch: owner page first; 2468 accepted.
- Then: NOT progress, not Home — the first-run setup page, up already at +1 s, unchanged at +3 s,
  still there at +120 s on the small fixture. No error text anywhere. The silent claim never completes.
- Contrast: row 1's locked path reached Home with setup equally unanswered, so setup itself is not the blocker.
- The padded 128 MB repeat was not run: the small file already never completes, so padding can only be worse.

## Row 4 — "Not mine" after the owner PIN — behaves as the page promises (row4/)
- after Not mine: the first-run setup page; answering "Just me or my business" leads to the New tax profile
  form — the promised empty room.
- file byte-identical: PROVEN — sha256 of the planted file at the device root sampled every 0.5 s through
  the run never changed and equals the staged fixture (row4/byte-identity.txt).
- does the page come back at the next launch: the relaunch half is UNVERIFIED — the runner's second cmd-q
  resolution fails with "unknown binding menu.eBIRForms/Quit eBIRForms#38" (harness quirk, hits every
  second quit in one recipe across rows; not the app).

## Row 5 — kill during the move — PASS (row5/, 2/2 green)
- 128 MB padded locked file; external watcher SIGKILLed the app at migration step "unlocked" (credential
  passed, move running).
- relaunch: owner page first; 2468 opens; the old-file page RETURNS; 1357 finishes the move (45 s for the
  padded file); Home lists the older taxpayers.

## Row 7d — Lock key in front of the old-file page — REPRODUCES THE IPHONE FAILURE (reported at once)
- after cmd-l: the owner PIN page does NOT come back; the old-file page stays up, live (row7d/).
- depth test (row7d2/): typing 1357 on the stuck page does NOT open anything — the host gate holds, no
  frame, no merge. But the on-screen text at +3 s is PIN cells filled + a spinner on "Use this computer's
  login", NO error sentence — the refusal is not surfaced to the person.
- cold relaunch half unverified (same cmd-q harness quirk).
- (a) window close + Dock reopen: not drivable — cmd-w is not a registered keybinding and the harness has
  no Dock/close control. (b) cmd-h: the chord exists but the runner's menu resolution fails the same way
  as the second cmd-q. (c) display sleep / lock screen: not attempted — locking the cloud Mac's screen
  risks the build machine session itself.

## Row 6 — the offer, Add — PASS, with the stale-list fault confirmed (row6/, 4/4 green)
- account with its own taxpayer (555-555-558) + unlocked older file: launch -> owner page first,
  no offer while locked; 2468 -> the offer returns; Add -> Home in under a second, toast "Restored 6 items."
- Home lists the older data everywhere EXCEPT the glance: Open deadlines shows "0619E - November 2026 -
  Legacy Fixture Taxpayer", but "Each taxpayer at a glance" lists ONLY the account's own ROW6 taxpayer.
  The two older taxpayers are missing from the glance: the known stale-list fault, same shape here.

## Row 8 — the same in front of the offer — the lock fails twice (reported at once on 2026-12-04)
- cmd-l in front of the offer: the owner PIN page does NOT come back; the offer stays up, live (row8/).
- clicking "Not now" on the stuck offer: full Home in half a second WITHOUT typing the owner PIN again —
  sidebar, own taxpayer in the glance and context pill, everything (row8b/, all steps green, screen
  recording row8b-recording.mp4 of the whole row). The host meanwhile IS locked (row 7d2's refusal proves
  the engine state), so the shell path around the lock is cosmetic on this flow.
- (a) window close and (b) hide: not drivable through the harness (see row 7); the cmd-l evidence is the
  direct desktop twin of the iPhone failure.
## CORRECTION (rows 7/8), proven on the same build after the first push of this table

The first read of rows 7 and 8 ("the lock is bypassed") was WRONG and is retracted. Proven:
- In code: lockApp()'s first line is `if (!chromeVisible()) return;` and chromeVisible() is false whenever
  a migration page is in front — Cmd+L in front of the offer or the old-file page is a NO-OP: nothing is
  locked, in the shell or the host. Rows 7d/8 never locked anything; "Not now" reaching Home was the
  correct continuation of a session that had passed the owner PIN.
- Control (row9a/, 4/4 green): Cmd+L at Home DOES bring the owner PIN page — the key works where chrome
  is visible.
- Decisive (row9b/): a REAL lock (display sleep -> lockOwnerNow) in front of the offer, then "Not now":
  the OWNER PIN PAGE comes, not Home. The real lock behaves correctly on these pages.
The finding that stands: the Lock key does nothing while a migration page is in front — the person
believes they locked the app and nothing happened (shell gap, fix item 6) — NOT a lock bypass.

## Row 10 — REAL lock in front of the old-file page, then 1357 (row10/, all steps green)
- display sleep + wake with the old-file page up: the page STAYS displayed after wake (the shell does not
  re-render it away even though the host is now locked — same staleness shape as the migration pages).
- 1357 typed: no frame, nothing opens. On screen at +3 s: PIN cells filled, a spinner on "Use this
  computer's login", and NO refusal sentence yet — the other Mac's "unlock the owner room before opening
  the older data" did not appear within 3 s here (possibly a longer wait; flagged, not contradicting).
