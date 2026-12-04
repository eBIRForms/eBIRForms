# PR #1120 iPad proof (head 3536f63e)

Device: `ebir-535-ipad3`, iPad Pro 11-inch (3rd generation), iOS 26.5, gpui-agent, mock accounts on loopback. No live account server, relay, or BIR endpoint.

## Required reset-email path, three runs

| run | result | mock reset mail proof |
|---|---|---|
| 1 | PASS, 3/3 recipes | runner: mock account recorded the code mail and the notice mail |
| 2 | PASS, 3/3 recipes | runner: mock account recorded the code mail and the notice mail |
| 3 | PASS, 3/3 recipes | runner: mock account recorded the code mail and the notice mail |

Each run drove: lock page -> Forgot PIN with the device-owner proof unavailable -> `We sent a 6-digit reset code to ac•••@example.com` -> wrong code `000000` leaves the old owner PIN usable -> correct mock-recorded code -> Set PIN -> Home. The masked account is the signed-in mock account (`ac•••@example.com`). Run 1's screenshots and full recording are in `email-run1/`; the per-run reports are in each `email-runN/`.

## Face-ID-enabled Forgot PIN order

`faceid-order/recording.mp4` is the complete recorded pass. Face ID was enrolled and accepted at the app's first-setup biometric offer before the lock test. The observed page order was:

1. Unlock eBIRForms lock page: masked account, owner PIN boxes, `Forgot PIN?`.
2. Tap `Forgot PIN?`.
3. The OS Face ID sheet appears first; no email-code panel is present yet.
4. A non-matching face produces the OS sheet `Face Not Recognized` with `Try Face ID Again` and `Cancel` (`faceid-first.png`).
5. Cancelling that sheet returns to the same lock page and only then opens the email fallback: `We sent a 6-digit reset code to ac•••@example.com` plus six code boxes (`email-after-faceid-cancelled.png`).
6. The correct mock-recorded code opens Set PIN.
7. The new PIN entered twice and Done returns Home.

## Rotation and split view

Rotation: PASS. The iPad was rotated on the code page; the six boxes remained visible and usable, and the recording shows digits continuing to enter in landscape (`rotated-code-page-simulator.png`).

Split view: NOT PROVEN. I opened the iPadOS app switcher and attempted the Dock/app-card split-view gestures, but the iOS 26.5 Simulator did not act on the synthetic mouse gestures available to this Mac/gpui-agent harness. This is a proof-harness limitation, not evidence of a product defect; no split-view product behaviour is claimed here.
