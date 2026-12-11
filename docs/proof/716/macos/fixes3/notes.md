driver: gpui-agent-cli 0.5.0

commit proved: 55136a8e79837453ec1debc3e38e4f27bd0c3f50 (proof-review/1160-fixes; the commit changes agent-recipes/e2e/p716-guide.json only — the press on the TIN now waits for Item 6's lit frame before the picture)
date: 2026-12-12, macOS (Apple Silicon)

Per-suite results (just e2e macos <suite>):
- p718-suite: 2 pass (setup-2551q, proof) — pictures in p718/
- p716-suite: 5 pass (setup-2551q, toolbar-and-keys, form-guide, outline, info) — pictures in p716/
- p716-other-suite: 2 pass (setup-other-form, other-form) — pictures in p716-other/
- p716-video-suite: 2 pass (setup-2551q-q2, video) — no driver pictures

Receipts are the runner's report.json per suite, home paths scrubbed; each names app_commit 55136a8e.
