Driven macOS proof at evidence merge `bfaaf1290d9af361af1ddf92230c225341135e6b` (implementation `9901386eed10baf78462973cf388a43791ad3721`, with the ordered dependency merges): **2 recipes passed**, mock counts **ticket 1 / submission 0**, and the visible practice sentence is on screen.

![before](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ba7ea22da7673bc4c3c298d9cf1806c0b7ebd9a4/macos/before.png)

![after](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ba7ea22da7673bc4c3c298d9cf1806c0b7ebd9a4/macos/after.png)

![flow](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ba7ea22da7673bc4c3c298d9cf1806c0b7ebd9a4/macos/review-account-refusal.gif)

Full MP4: https://github.com/eBIRForms/eBIRForms/blob/ba7ea22da7673bc4c3c298d9cf1806c0b7ebd9a4/macos/review-account-refusal.mp4

This run proves the server-refusal path, not the app-only fallback: the relay client registers with the loopback mock (`POST /api/devices`), then the exact sequence is one `POST /api/tickets` answered `account_practice` and no `POST /api/v2/submissions`. The runner now asserts those counts for this suite. Nothing contacted the production relay or real BIR.
