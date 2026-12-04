# #527 box 6 cross-account save proof, macOS, main 26455b3b

Scratch suite `cross-account-save-suite.json` (never committed to the app tree; copy here for reproduction),
run with `python3 scripts/e2e macos draft-527-cross-suite --accounts mock` — mock accounts against the loopback
mock account server, `BIR_SFTP_DRY_RUN=1`, nothing live. Evidence run: `macos-20261204-025650`, **18 pass**.

What it proves, reading the receipts in order:

1. `06-draft-type-commit` — account A types 1234 into the 2551Q's item 16 and commits it (`1,234.00`).
2. `08-window-save` — the server has ended A's session but the gate has not risen yet; 777 typed into item 17
   in this window still commits (`777.00`). See window-save-777-committed.png.
3. `09-gate-up` — the shell's own tick raises the sign-in gate without a click, 4m35s after the server end on
   this idle form page (the idle account-validation bound is five minutes; a queued return's faster poll
   discovers it in seconds — the latency observation in the issue comment). gate-up.png.
4. `15-b-box-empty` — account B signs in through the gate, completes first-run setup and opens its own fresh
   2551Q; item 16 and item 17 both read EMPTY (machine-checked asserts; b-item16-empty.png, b-item17-empty.png).
   Nothing typed under A landed in B's room.
5. `18-a-reopen` — B signs out, A signs back, the return reopens from Filings: item 16 reads `1,234.00` and
   item 17 reads `777.00` (a-reopen-item16-1234.png, a-reopen-item17-777.png). Both saves — before the server
   end and inside the window after it — landed in A's own room and nowhere else.

Earlier runs of the same audit: `527-server-ended-gate` 12/12 and `527-server-ended-positive` 9/9 at fb6a129d
(evidence `macos-20261204-002712` / `macos-20261204-003853` on the machine).
