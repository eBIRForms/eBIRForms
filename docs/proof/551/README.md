# #551 box 2: the once-only app-password notice, driven on macOS

The planted legacy fixture (a pre-rooms 0.2 database) carries the fixture taxpayer's inbox connected with Google
sign-in. The `inbox-google-notice` suite plants it, signs in against the loopback mock account server and drives the
taxpayer's Confirmation inbox section. The carried inbox reads "Connected as legacy-inbox@example.test" and the
once-only plain-words line shows: "Google sign-in is not available in this version. Disconnect and use an app
password." Receipt tracking is active — the mailbox keeps tracking, the notice only says the sign-in method is gone.

- `notice-line.png` — the section with the notice line, driven (the assert step's own screenshot).
- the driven flow GIF (9.4 s) is not in this folder: it is inline in the pull request's evidence comment and on the `proof-media/` branch named there.
- `inbox-google-notice-receipt.json`, `suite-report.md` — the runner's receipt and report of the green run.
- The full MP4 is on the `proof-media/` branch named in the pull request's evidence comment.

Proof runs need the data plane to answer in a planted run: main plus fix/884-agent-bootstrap merged locally
(#884: without it nothing listens on the data plane in any planted run) until that pull request lands. The run here:
main 871bdf34 + #873 (58c84829) + #884 (d4b55dc1), kit at 88cc9f247 (the secure-field focus backport), mock accounts,
`just e2e macos inbox-google-notice --accounts mock`: sign-in-mock pass, inbox-google-notice pass, app.info answered.
