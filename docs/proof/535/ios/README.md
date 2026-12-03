# iPhone device proof — issue #535 (lock / biometric / client handoff)

Device: iPhone 18 Pro Max simulator, iOS 27.0, Xcode 27. App 7b426ced + post-fix working tree (blank-after-PIN and
biometric-prefetch fixes), NSH c47f05ef, nsh CLI 0.6.1. Mock accounts only: loopback mock account server 127.0.0.1:3008,
BIR_AUTH_BYPASS=0, BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1, SIMCTL_CHILD_EBIR_TEST_OS_LOGIN=1 (real LAContext),
per-run scratch device dir. gpui-agent CLI 0.5.0 + proof recipes in ./recipes drove all in-app input. System-level only:
Simulator Face ID menu, simctl launches, notifyutil biometric posts. No codes/PINs appear in any artifact (driver redacts).

## Per issue box

| box | verdict | file |
|---|---|---|
| background then foreground: PIN lock page shows first | MET | bgfg-foreground-first.png/.tree.json — after backgrounding to Settings and foregrounding, owner-lock-page is the FIRST thing showing; lock-biometric and lock-client-sign-in also present |
| app switcher / logo cover | NOT SHOWN | not observable in this harness before the process/foreground transitions; no capture |
| biometric offered when enrolled + enabled (after fix) | MET | lock-offered-biometric-client.png/.tree.json — lock-biometric "Unlock with Face ID" present on the lock page |
| matching face unlocks | MET | after-biometric-match.png/.tree.json — lock-biometric pressed, pearl.match posted via `xcrun simctl spawn <udid> notifyutil -p com.apple.BiometricKit_Sim.pearl.match`; the lock page is gone afterwards (the room opens in helpdesk access mode onto its per-taxpayer sign-in page) |
| non-matching face falls back to PIN | MET | after-nomatch-pin-visible.png shows the simulator's Face Not Recognized prompt; after-nomatch-cancel-pin-visible.png/.tree.json shows the lock page with the PIN cells after Cancel; after-pin-unlock-after-nomatch.png/.tree.json shows the correct owner PIN then opening the frame |
| biometric not offered when not enrolled | MET | lock-unenrolled.png/.tree.json + settings-security-unenrolled receipts (first operator) — no lock-biometric control while unenrolled |
| client handoff: lock offers Client sign-in | MET | lock-offered-biometric-client.tree.json — lock-client-sign-in present |
| client cannot reach owner pages | MET | client-owner-page-refused.png/.tree.json + client-search-owner-page-receipt.json (first operator) |
| owner biometric ends client session to LOCKED | MET | client-active-for-owner-bio.png/.tree.json shows the client session; lock-before-owner-bio-client-end.png/.tree.json shows the locked page before owner proof; locked-after-owner-bio-client-end.png/.tree.json shows the LOCKED page after the matching owner Face ID (frame absent); after-owner-pin-unlock-post-client-end.png/.tree.json then shows the owner opening the frame, with the client scope cleared |
| biometric control path | documented | biometric-control-path.txt + this run: notifyutil posts `com.apple.BiometricKit_Sim.pearl.match/.nomatch` and `com.apple.BiometricKit.enrollmentChanged` work via simctl spawn; Simulator > Features > Face ID menuitems pressable through macOS accessibility; no simctl biometric verb exists in Xcode 27 |

## State notes a reader needs

- The mock account server is in-memory: when it was restarted mid-proof, every saved device session invalidated and both
  devices booted to the cloud gate. Re-sign-in with the same invented example.com addresses restored the rooms.
- A leftover `taxpayer_sign_in_tin_root` row in the room settings (client handoff scratch state) made even owner sign-in
  fail with "A client cannot use this part" until the row was deleted per instruction. Not proven a product bug.
- First-run blank-after-PIN bug and the missing biometric prefetch were fixed red-first during this proof; before-fix
  evidence is in bug-blank-after-unlock-*.
- The owner-biometric/client-session proof used a freshly signed-in client after the owner lock was re-enabled. The visible
  pass/fail evidence is the tree sequence named in the table; no PIN or mock code appears in any artifact.
