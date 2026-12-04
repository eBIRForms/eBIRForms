# #1120 iPad background/foreground row at b52efc73

| check | result |
|---|---|
| Reset-code page before background | PASS: `lock-reset-code` visible with the masked mock account |
| Away duration | PASS: 15 real background transitions, about 30 seconds, Safari/example.com in front; the app was not killed |
| Return | PASS: tapping the simulator's back-to-app control restored the same resident app and the code page was still present |
| Mailed code | PASS: the deterministic mock code verified, Set PIN completed, and Home appeared |

`desktop-recording.mp4` is the full screen recording. The screenshots/receipts in the run folders show the code page before and after the 30 seconds and the Set PIN/Home completion. The runner's ordinary foreground path kills and relaunches the iOS app, which would not answer this row; for this proof only, foregrounding was the person's back-to-app tap while the app remained resident.
