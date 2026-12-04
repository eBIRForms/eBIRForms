# #1029 evidence — macOS lock coverage at pushed head 7e330568

`lock-forgot-mock` ×2 and `lock-no-biometric` ×2 on macOS with mock accounts at the pushed head
`7e330568d7ef15aeb228547a79b7650d0909030d` (merge of main `d18172d0`): all four runs pass. The macOS
variant drives the mod+l chord (takes focus on the desktop layout), the Forgot-PIN note appears
(the mock owner proof answers unavailable), and the owner PIN unlocks the same room.

iPhone/iPad ×2 passes were proven on the rehearsal tree (same recipe content); re-confirmation on
the pushed head is pending build-machine disk. Run receipts and screenshots in the four folders.
