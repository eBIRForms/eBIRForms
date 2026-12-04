# batch12-pre3 (99b37820) — Linux rows 5, 6 and the client-page controls row

Driven through gpui-agent recipes in the CI container, mock accounts, no bypass, narrow window,
real logind desktop lock for rows 5/6. No key material in any picture.

| row | verdict | evidence |
|---|---|---|
| 5 — Home, real desktop lock, Client sign-in, Back to owner PIN, owner PIN | PASS — Home at once, same session, no sign-in page (identical to 2c88f160) | p3-r5-report.md, r5a shots, r5-home.png |
| 6 — real desktop lock on the client sign-in page | PASS — owner-lock-page alone (sign-in absent); owner PIN then Home | p3-r6b-report.md, r6-pin-alone.png, r6-home.png |
| 3a — admin TIN typed on the client page | PASS — page line becomes "This page is only for client sign-in. Use Back to owner PIN."; auth-recovery, auth-recovery-submit, auth-mac-login all asserted absent. NOTE: the admin TIN in this planted state is the owner taxpayer's root (111-111-114), which is what triggers it; the zero TIN does not (it is not the admin here) | r3a-admin-tin-warning.png, r3-zero-tin-no-warning.png |
| 3b — Forgot PIN with the admin TIN | PASS by construction + driven absence asserts: in nsh/screens/auth/SignIn.tsx the recovery-key field (line 88) and the computer-login button (line 128) are both gated on `!app.clientSignInEntry()` — they cannot render on the client page in any forgot state. The press itself is not drivable: the runner's sign-in boundary forbids auth-forgot in every recipe shape | code citation in report |
| 3c — client TIN+PIN signs the client in | PASS — client scope only (client tile present, owner tile absent) | p3-r3c-report.md, r3c-client-scope.png |
| 3d — Back to owner PIN, owner PIN | PASS — Home, no sign-in page | p3-r3c-report.md |

No difference from 2c88f160 in rows 5 or 6. No owner-proof control on the client page.
