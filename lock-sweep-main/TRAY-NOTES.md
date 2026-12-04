# lock-sweep-main operational facts (Windows box, 1600x1200)
- nsh CLI must be 0.6.1: ~/BuwizNsh/tools/bin/nsh.exe was REPLACED with the 0.6.1 copy
  from C:\Users\Administrator\repos\job573\tools\bin\nsh.exe; the 0.8 hexuria build is
  backed up as ~/BuwizNsh/tools/bin/nsh-0.8-backup.exe (restore it for #946 work).
- App window HAS a native title bar; native X click at (rect.right-23, rect.top+12) works.
  X immediately locks (closePressed) AND shows in-app "Close eBIRForms?" dialog;
  "Hide to tray" button is an in-app control (testID close-ask-hide) — click via gpui.
  In-app physical position of Hide-to-tray ~ (869,510) when window at (0,0,1456,908).
- After hide: window gone from EnumWindows. Tray icon is in the OVERFLOW popup, not the strip.
  REOPEN RECIPE (verified live 2026-12-04): click chevron (1423,1180); wait 1s; the popup panel
  sits above the taskbar around x 1360-1500, y 1040-1150; hover-sweep the popup grid to evict
  zombie icons from killed runs; the live eBIRForms sun icon settles at (1424,1138);
  SINGLE click reopens the window. Other sun positions seen before eviction:
  (1423,1097),(1462,1097),(1382,1138). Right-click menu untested; double-click unneeded.
- gpui-agent snapshot/click keeps working while the window is hidden (agent plane is in-process).
- visible-strip icons: chevron btn 1411-1435, SysPager icons 1435-1483 (network, speaker), clock 1483-1547.
- Chrome (Devin browser) can cover the app window: minimize it or clicks hit Chrome. EnumWindows
  still lists the app as visible even when covered — visibility != frontmost.

## sweep progress
- row question DONE (row-question/receipt.json): close-ask shown, hidden, tray reopen at (1424,1138) FIRST TRY.
  After reopen: owner-lock-page in front ("Unlock eBIRForms", PIN, Forgot PIN?, sign out) — question page NOT in front.
  Caveat: question cards don't expose setup-solo/setup-helpdesk ids in the gpui tree (only n-ids);
  1-page-before-lock.png confirms the question page WAS up. probe click setup-solo rc=1 moot.
  VERDICT question: owner lock in front, page covered — correct behavior.
- remaining rows: setpin helpdesk-pin recovery-key hello(absence) forgot newtaxpayer client-signin security form printpreview(driver unwritten)
- run rows with: python sweep.py <page> C:\...\row-<page> (mkdir not needed, sweep makes OUT)
- kill stray mock_account on port 3008 between runs if runner complains
- IMPORTANT: first line of every report = free GB; final push only proof-media/524-windows folder lock-sweep-main

## UPDATE 16:55 — sweep status and key results
ROWS DONE (verdicts):
- question: owner-lock in front after reopen; correct. receipt row-question/
- setpin: NO lock page (set-pin still up, accepts input) — JUDGED BY CONDUCTOR: BY DESIGN (no owner PIN exists yet).
- helpdesk-pin: owner-lock in front; correct.
- recovery-key: CONFIRMED HOLE — stale setup-key page mounted beside lock; controls act.
- recovery-key-csi (row2 redo, row-recovery-key-csi/): pressed lock-client-sign-in no PIN:
  PIN page LEAVES TREE ENTIRELY; recovery-key page BARE ON SCREEN (screenshot 3-after-client-signin.png
  shows plaintext recovery key!); "I wrote it down" opens the full app FRAME as admin without owner PIN.
- recovery-key-save (row-recovery-key-save/): through bare frame the New-tax-profile form accepts typed input
  BUT save refused: red banner "Sign in to Buwiz before using eBIRForms." (screenshot 7-after-save.png);
  Settings>Security not reachable from bare frame. Room still locked at host on Windows.
- forgot: lock-forgot-note is part of lock screen itself — correct/by design.
- client-signin: owner-lock in front; correct. security: owner-lock in front; correct.
- newtaxpayer: VISUAL hole — bare New tax profile page visible ON SCREEN below the PIN page (row-newtaxpayer/3-after-reopen.png)
- form: rerun with fixed driver (tax year + 2551Q seeding now in sweep.py to_form); form page opened with
  half-typed box fp-frm2551Qv2018:txtSheets=125 BUT tray reopen FAILED all 6 candidates — row INCOMPLETE,
  needs rerun once tray fixed. ids_after (hidden-window snapshot) shows owner-lock-page only.
- printpreview: INVALID both times — fp-print never found because form driver was broken; needs rerun.
- hello row: document absence (Windows Server, no Hello; after set-pin-done flow goes straight to setup question).

TRAY REOPEN FLAKY: worked first try in rows question..security, then form row missed all 6 candidates.
Popup chevron TOGGLES so repeated open/close uncertain; desktop wallpaper is saturated blue so pixel scan useless.
NEXT FIX: dense-grid click inside popup region (x 1365-1495 step 13, y 1055/1095/1135) reopening chevron between
tries; OR fallback: relaunch binary (singleInstance activates existing window) — note as deviation if used.
csiprobe.py exists: CSI_DRIVER=<driver-key> python csiprobe.py runs generic client-sign-in probe for any page.
Still to run: form redo, printpreview redo, csi probes for helpdesk-pin/security/forgot(if time).
PUSH at end: proof-media/524-windows folder lock-sweep-main with screenshots+receipts. hexuria identity check before push.

## UPDATE 17:55 — near-final results
- TRAY SOLVED PERMANENTLY: find_sun() warm-pixel scan of strip band (1385,1162,1490,1198) then popup;
  sun sits in VISIBLE STRIP at ~(1422,1177) when app hides — NOT the overflow. Reopens first try every time.
- form row COMPLETE: owner lock alone after reopen; typing probe refused pre-PIN; after typing owner PIN the
  form returns with the typed value (typed 125, box displays "12" — note discrepancy, possibly 2-digit field or lost char).
- printpreview COMPLETE: preview is a second OS window "BIR Form 2551Q · Q4 2026"; on lock it CLOSES —
  not visible while locked, not after reopen; print ids gone from tree. Cannot be read/printed without PIN. SECURE.
- newtaxpayer VISUAL PROOF: 4-after-probe.png shows "PROBE" text sitting in the Registered-name field typed
  WHILE THE PIN PAGE WAS UP — controls act without owner PIN.
- recovery-key VISUAL PROOF: 3-after-reopen.png shows plaintext recovery key visible below the PIN page
  WITHOUT even pressing anything (no csi probe needed for exposure).
- evidence staged in proofmedia524/lock-sweep-main/ (clone of proof-media/524-windows at 16cd69d hexuria)
- RUNNING NOW: csi probes for helpdesk-pin and security (shell csiruns); then final table + push.
