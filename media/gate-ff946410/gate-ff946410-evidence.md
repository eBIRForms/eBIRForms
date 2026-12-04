# Gate proof on ff946410 (rehearse/1070-on-batch10 = 09a932c7 + rustfmt/clippy + the first-claim gate)
Driven through gpui-agent on Linux, mock accounts (gate on, no auth bypass), dry-run, scratch devices.
Screenshots are real app-surface PNGs (gpui-agent screenshot, docker-copied out of the container).

## ROW 1 — hole inverted, 3/3 PASS (rounds a,b,c identical)
Fresh device each: sign-in, owner PIN 2468, setup NEVER answered, nothing saved, LOCKED fixture planted.
- FIRST PAGE: owner-lock-page, no legacy-unlock anywhere.
- File hash at first screen unchanged (be926c0bc93a9858 before = after).
- 1357 typed in the owner lock: REFUSED — on-screen sentence "Wrong PIN." — still locked, file hash still unchanged.
- 2468: the old-file PIN page appears (legacy-unlock).
- 1357 there: Home with BOTH older taxpayers at once (home-tp-111111114 + home-tp-123456788); legacy file consumed (gone from device root).

## ROW 2 — unlocked file, 3/3 consistent
Same hole setup, UNLOCKED fixture.
- FIRST PAGE: owner-lock-page.
- After 2468: the SETUP page is what is on screen (the unanswered first-run setup) at ~1.9 s; NO offer ever appears;
  the file is ALREADY CONSUMED inline (bir_data.db gone from the device root before setup is answered) and the room
  database already holds both profiles (read-only check on the earlier r2a device: 11111111400000 + 12345678800000).
- Answering setup-solo: straight to Home — and YES, the older taxpayers are on Home AT ONCE
  (home-tp-111111114 + home-tp-123456788, no relaunch needed: this path refreshes inline, unlike the job-A row-1
  "Add" path whose list was stale until a relaunch).

## ROW 3 — the real upgrade, 3/3 consistent
Fresh device, LOCKED file planted before the first launch, no account anything.
- VERY FIRST screen: the cloud gate (sign-in). The legacy page does not precede the gate.
- After sign-in: the OLD-FILE PIN page comes FIRST — before the forced Set-PIN page, which never appears at all.
- 1357: straight into Home with both older taxpayers at once; no Set-PIN, no setup page.
- Quit, relaunch: the OWNER PIN page comes up. 1357 OPENS it (lock gone) — NOTE: the landing is the helpdesk client
  sign-in page (auth-tin, "Enter your TIN and your PIN. The help desk admin signs in with TIN 000-000-000."),
  because the fixture carries access_mode=helpdesk, not Home. The owner lock itself opens: still-locked=False.

## ROW 4 — job-A regression, once each: PASS
- A1 (unlocked, full setup): owner-lock first; 2468; the offer RETURNS; Add them; Home — and the list is the STALE one
  again (only A's own home-tp-111111114; the stale-list fix is not in this head, as expected).
- A2 (locked, full setup): owner-lock first; file hash unchanged; 2468; the old-file page; 1357; Home with BOTH at once.
- A3 (nothing pending): 2468 straight to Home; zero legacy/offer ids.

## ROW 5 — the offered-again question: NO, never offered again (the file leaves the root at the first unlock)
On r1a (room already holding BOTH fixture TINs from the row-1 merge), the same LOCKED fixture planted again:
- cycle 1: owner-lock first; after 2468 the LEGACY-UNLOCK page (the file is still locked-shaped; no migration offer).
  1357: Home. The file is GONE from the device root — set aside as bir_data.offered-20261204T134103395Z.db
  (SHA of the aside file = the locked fixture's, timestamp matches this cycle), even though every TIN in it was
  already in the room, so "all of it was taken" counts exact-match duplicates as taken.
- cycle 2 (relaunch, owner PIN): NOT offered again, not the legacy page either — nothing to offer; the aside file
  is never re-read. (The landing after the owner PIN here is the helpdesk client sign-in page: the room inherited
  access_mode=helpdesk from the fixture's settings, since the first-claim room never had a mode set.)
- "No" and "Not now" therefore never get a chance to appear on this path: there is no re-offer, once is the most.
  NOTE the difference from job-A row 2 on 09a932c7, where the same overlap left bir_data.db at the root: on ff946410
  it is set aside — behavior changed with the gate line, apparently by design; flagged in case it is not.

## Recording
gate-ff946410-row1-recording.mp4: 16 real app-surface frames (1 fps) of a fourth row-1 round: relaunch,
owner-lock first, 1357 refused, 2468, the old-file PIN page, 1357, Home with both older taxpayers.
