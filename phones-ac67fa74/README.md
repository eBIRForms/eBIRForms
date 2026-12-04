# #1070 first-claim phone proof at `ac67fa74`

Exact tree: `origin/rehearse/1070-gate-merged` at `ac67fa74809cf735ab632cc50f8ce4cb7b55fab1`.
Both devices used gpui-agent recipes, mock accounts, no authentication bypass, dry-run safety, and the locked older-data fixture whose old PIN is `1357`. The owner PIN for rows 1–3 and 5 was `2468`. The mock sign-in code was read from the mock sequence, not assumed.

Row 3 is the already-reported shell defect: the room locks in the host, but the cached old-file page remains drawn after return. Row 4 is recorded with the conductor's corrected expectation, including the help-desk admin refusal.

## iPhone 17 Pro, iOS 26.5

| row | result | on-screen text and proof |
|---|---|---|
| 1. The door closed | PASS | After terminate, planting the locked fixture and launch, **“Unlock eBIRForms”** came first and no old-file page was present. `1357` on the owner page was refused with **“Wrong PIN.”** `2468` then showed **“This older data is locked.”**; `1357` there opened Home with the older taxpayers and **“Restored 4 items.”** Recording: [row1.mp4](iphone/row1/row1.mp4); key screens: [owner first](iphone/row1/001-owner-first.png), [wrong PIN](iphone/row1/004-wrong-refused.png), [locked old file](iphone/row1/008-legacy-text.png), [Home](iphone/row1/010-home.png). |
| 2. Owner page away 30 s | PASS | After 30 seconds in the background and return, the page was still **“Unlock eBIRForms”**, nothing else: [screenshot](iphone/row2-3/row2-owner-after-30s.png). |
| 3. Old-file page away 30 s | FAIL | After 30 seconds away and return, the owner PIN page did **not** come back. The cached old-file page stayed visible with **“This older data is locked.”**: [screenshot](iphone/row2-3/row3-failure.png). |
| 4. Real upgrade | PASS, as amended | Owner PIN page first; `1357` opened it; the help-desk **“Sign in”** page appeared with **“Enter your TIN and your PIN. The help desk admin signs in with TIN 000-000-000.”** Admin `000-000-000` + fixture PIN `1357` was refused: **“Wrong TIN or PIN. Try again.”** [screenshot](iphone/row4/admin-pin-refused.png). |
| 5. Face ID enabled | PASS | The lock page showed **“Unlock with Face ID”**; Face ID unlock then showed **“This older data is locked.”**, and `1357` opened Home with the older taxpayers. Recording: [row5.mp4](iphone/row5/row5.mp4); key screens: [lock](iphone/row5/001-lock.png), [Face ID button](iphone/row5/002-biobutton.png), [locked old file](iphone/row5/006-legacy-text.png), [Home](iphone/row5/003-home.png). |

Runner reports: [row 1](iphone/row1/report.md), [rows 2–3](iphone/row2-3/report.md), [row 4](iphone/row4/report.md), [row 5](iphone/row5/report.md).

## iPad Pro 11-inch (3rd generation), iOS 26.5

| row | result | on-screen text and proof |
|---|---|---|
| 1. The door closed | PASS | After terminate, planting the locked fixture and launch, **“Unlock eBIRForms”** came first and no old-file page was present. `1357` on the owner page was refused with **“Wrong PIN.”** `2468` then showed **“This older data is locked.”**; `1357` there opened Home with the older taxpayers and **“Restored 4 items.”** Recording: [row1.mp4](ipad/row1/row1.mp4); key screens: [owner first](ipad/row1/001-owner-first.png), [wrong PIN](ipad/row1/004-wrong-refused.png), [locked old file](ipad/row1/008-legacy-text.png), [Home](ipad/row1/010-home.png). |
| 2. Owner page away 30 s | PASS | After 30 seconds in the background and return, the page was still **“Unlock eBIRForms”**, nothing else: [screenshot](ipad/row2-3/row2-owner-after-30s.png). |
| 3. Old-file page away 30 s | FAIL | After 30 seconds away and return, the owner PIN page did **not** come back. The cached old-file page stayed visible with **“This older data is locked.”**: [screenshot](ipad/row2-3/row3-failure.png). |
| 4. Real upgrade | PASS, as amended | Owner PIN page first; `1357` opened it; the help-desk **“Sign in”** page appeared with **“Enter your TIN and your PIN. The help desk admin signs in with TIN 000-000-000.”** Admin `000-000-000` + fixture PIN `1357` was refused: **“Wrong TIN or PIN. Try again.”** [screenshot](ipad/row4/admin-pin-refused.png). |
| 5. Face ID enabled | PASS | The lock page showed **“Unlock with Face ID”**; Face ID unlock then showed **“This older data is locked.”**, and `1357` opened Home with the older taxpayers. Recording: [row5.mp4](ipad/row5/row5.mp4); key screens: [lock](ipad/row5/001-lock.png), [Face ID button](ipad/row5/002-biobutton.png), [locked old file](ipad/row5/006-legacy-text.png), [Home](ipad/row5/003-home.png). |

Runner reports: [row 1](ipad/row1/report.md), [rows 2–3](ipad/row2-3/report.md), [row 4](ipad/row4/report.md), [row 5](ipad/row5/report.md).

## Harness note

The phone/iPad simulator's app-switcher privacy cover can remain up after the simulator Face ID sheet until the resident app is foregrounded again. The proof harness foregrounded the same resident app after the Face ID answer before typing the old PIN; it did not kill or relaunch the app at that point.
