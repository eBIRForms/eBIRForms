# Future #1070 Linux proof (09a932c7, rehearse/1070-on-batch10)
Driven by hand through gpui-agent on Linux, mock accounts (gate on, no auth bypass), dry-run, scratch device2.

## ROW 1 (unlocked fixture) — offer returns after owner PIN; older taxpayer appears ONLY AFTER RELAUNCH
Setup: sign-in account-a (code 246814), owner PIN 2468, solo, one taxpayer saved via profile.save
(11111111400000 "Juana Santos", verified in profile.list). Quit. UNLOCKED plain fixture planted at device2 root
(fixture profiles: 11111111400000 [same TIN collision] + 12345678800000). SHA before c57e4f6d...
Relaunch: owner-lock-page FIRST (owner-lock-pin/heading, lock-forgot, lock-sign-out). No offer visible.
Typed owner PIN 2468: the OFFER RETURNS — migration-offer + migration-offer-add "Add them to this account",
migration-offer-no "No", migration-offer-not-now; title "Tax profiles from an older version of eBIRForms were
found on this device."
Pressed migration-offer-add: Home shows. "Each taxpayer at a glance" (home-taxpayers) lists ONLY A's own:
home-tp-111111114. The older 123456788 NOT SHOWN — yet the room db ALREADY has both profiles
(read-only copy verified: 11111111400000 + 12345678800000, 2 rows). Legacy file consumed:
bir_data.offered-20261204T124929973Z.db.
Navigate to Calendar tab and back: still only home-tp-111111114.
RELAUNCH + unlock 2468 (no offer, straight to Home — nothing pending): home-tp-111111114 AND home-tp-123456788 BOTH.
=> LINUX ANSWER: No, not right away; not after another page and back; ONLY AFTER A RELAUNCH.

## ROW 2 (locked fixture) — PASS: owner PIN first, THEN the old-file PIN page returns
Locked fixture (--locked, old PIN 1357) planted (SHA be926c0b...), relaunch: owner-lock-page FIRST.
Typed owner PIN 2468: the OLD-FILE PIN PAGE RETURNS — legacy-unlock, "This older data is locked.",
"Old PIN, 4 digits" (legacy-unlock-pin), legacy-unlock-not-mine, support line. Exactly the fixed order.
Typed 1357: landed in Home — home-tp-111111114 AND home-tp-123456788 both listed.
Caveat: the room already held both profiles from row 1's merge (same fixture TINs), so the db row count was
already 2; the row-2 evidence is the ORDER (owner first, then old-file page) and the successful 1357 unlock.
Note: the locked bir_data.db was still present at the device root afterward (not renamed aside) — worth a look
whether a locked file whose content fully overlaps is meant to be consumed.

## ROW 3 (nothing pending) — PASS: 2468 straight to Home
Fixture removed, relaunch: owner-lock-page; typed 2468: straight to Home (home-dashboard), zero legacy/
migration/offer ids.

## ROW 4 (hole row on 09a932c7) — STILL OPEN, as expected (the first-claim gate is not in this tree)
Fresh device3: sign-in hole-a@example.com (mock code 246815), owner PIN 2468 set, setup page UNANSWERED,
nothing saved. App killed at the setup page. LOCKED fixture planted (SHA be926c0b...). Relaunch:
LEGACY-UNLOCK FIRST (legacy-unlock/legacy-unlock-pin/legacy-unlock-not-mine) — owner-lock-page NOWHERE.
Typed 1357 once: landed directly in Home (home-dashboard, fixture dues due-11111111400000-0619E-2026-11) —
2468 never typed, never asked. The legacy file was consumed (gone from device root; only sidecars remain).
=> the hole reproduces on this commit exactly as on 95b63598; the fixed head must invert this row.

Harness notes: gpui-agent type APPENDS (use set-value to replace); the mock account server rate-limits
per address after 5 codes ("Too many sign-in codes ... 60 minutes") — hole row used hole-a@example.com.
