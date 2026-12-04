# #524 door row + real upgrade row on Linux (ff946410)

Tree: rehearse/1070-on-batch10 at ff946410169225a181bd5641149e5b2b62175c13
(batch10-pre 6c7d70121 + box9 f56b13804 + first-claim gate 457f09d0 + one clippy relocation).
Real app on Linux, gpui-agent driven, mock accounts on loopback, no auth bypass.
The suites that drove the rows are beside this file (door-row.json, real-upgrade-row.json, ...).

## Door row — PASS (door/report.json: 2/2 recipes pass)

Spec: owner PIN 2468, setup never answered, nothing saved, a LOCKED older file with old PIN 1357:
the owner PIN page must come first; 1357 there refused; 2468, then the old-file page, 1357, Home.

One suite, one invocation, relaunch inside the proof recipe. The locked fixture is planted by the
operator script into the same device folder after the setup recipe passes and before the relaunch
(operator file setup only; the app is always driven by gpui-agent recipes).

- door/part1-shots/002-setup-unanswered.png — first launch stops at the solo/business choice:
  setup never answered, nothing saved.
- door/part2-shots/001-owner-lock-first.png — after relaunch the owner PIN page comes first.
- door/part2-shots/005-still-locked-shot.png — 1357 typed there is refused ("Wrong PIN."), still locked.
- door/part2-shots/012-legacy-appears.png — 2468 opens; the old-file page appears next.
- door/part2-shots/014-home.png — 1357 at the old-file page reaches Home.
- Assertions the shots do not show: legacy-unlock absent while the owner PIN page is up; frame absent
  while locked (receipt.json inside the reports).

## Real upgrade row — first half PASS, relaunch half OPEN QUESTION (upgrade/report.json)

Spec: no owner PIN yet: the old-file page first, 1357, Home; relaunch: owner PIN page, 1357 opens it.

- upgrade/part1-shots/002-legacy-proof.png — the old-file page comes first (asserts in the recipe:
  no owner PIN page, no set-pin page).
- upgrade/part1-shots/006-home-first.png — 1357 opens it and reaches Home in the same launch,
  the fixture's data in the room (Legacy Fixture Taxpayer, 0619E November 2026 draft).
- upgrade/part2-shots/001-owner-lock-first.png — after relaunch the owner PIN page comes first. PASS so far.
- upgrade/failure.png — OPEN QUESTION: typing 1357 at that owner PIN page did NOT reach Home.
  The app sits on a TIN+PIN sign-in page ("Enter your TIN and your PIN. The help desk admin signs
  in with TIN 000-000-000.") instead. Either the binding of the owner proof to the legacy credential
  routes the owner unlock through the TIN+PIN surface for a helpdesk-locked file (then the row's
  expectation needs the TIN+PIN drive), or this is the defect the row was meant to catch.
  Recipe receipt: owner-lock-first pass, legacy-hidden pass, type-owner-pin delivered, then
  wait_until frame timed out.
