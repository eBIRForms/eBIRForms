driver: gpui-agent-cli 0.5.0

commit proved: 96f57eaf55565dc0ddb632efad578d2c700ea84f (proof-review/1160-fixes; cargo test ran at its parent 3f79fceab81fb8f5ec0515762e7891fddf21ab27, which differs only in nsh/screens/form/session.test.ts)
date: 2026-12-11, macOS (Apple Silicon)

Part 1 totals: cargo test 211 passed / 0 failed / 3 ignored; nsh-check and nsh-build rc 0; headless per file: focusBridge 6/6, session 32/32, SheetCanvas 7/7, print 7/7, PreviewWindow 17/17, FormPagePreviewClick 8/8, session.previewSync 4/4, session.fixes 64/64, all43 45/45.

Per-suite results (just e2e macos <suite>):
- p718-suite: 2 pass (setup-2551q, proof) — pictures in p718/
- p716-suite: 5 pass (setup-2551q, toolbar-and-keys, form-guide, outline, info) — pictures in p716/
- p716-other-suite: 2 pass (setup-other-form, other-form) — pictures in p716-other/
- p716-video-suite: 2 pass (setup-2551q-q2, video) — no driver pictures; the screen recording is on branch proof-media/1160

Receipts are the runner's report.json per suite, home paths scrubbed.
