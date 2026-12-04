# Issue 942 Linux client hand-off proof

`before-email-gate.png` is the same driven recipe with `nsh/shell/desktop/Desktop.tsx` temporarily put back at the pull request's base: the owner lock's **Client sign-in** link lands on the email gate and `linux-client-sign-in-open` fails at `s9` (`before-report.md`).

The `after-*.png` files are the unmodified head. Client hand-off is switched on through Settings, a second non-admin taxpayer with a client PIN is seeded through the data plane, the client reaches the TIN + PIN page and it stays open, signs in, and Home shows only `E2E CLIENT TAXPAYER`. The owner then proves once, sees “Client sign-in ended. Enter the owner PIN again to unlock.”, proves again, and returns. The full Linux table is `after-report.md`; receipts are under `receipts/`.

The run used `--accounts mock` against the loopback mock account server only. Because this machine's host GTK is older than the pinned Linux runtime, the launcher also used the runner-only pinned-wrapper correction from pull request #913 locally; the app and recipes under test are the files in this pull request.

The evidence-comment GIF is a short excerpt of the driven Linux flow; the full MP4 is on the pull request's `proof-media` branch, not in `main`. The runner log names the app as `4129e7bd` because the proof ran before committing; its working tree is byte-for-byte the tree committed as `f5e4454c`.
