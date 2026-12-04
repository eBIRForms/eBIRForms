# Issue 451 Linux queue profile proof

`before-queue-profile-cards.png` is the same Linux smoke with `profile-facts` deliberately left out (`--only` omitted it): the fresh 2551Q keeps the business-start-date and income-tax-election cards, Check still reports attention, and `queue` fails at `s27a` (`before-report.md`).

`after-queue-send-dry-run.png` and `after-queue-ready.png` are the unmodified suite at the head of this pull request. `profile-facts` writes the year facts through the app's data plane, then `queue-send --allow-send` and `queue` pass against the loopback mock account server and dry-run relay only. The full Linux table is `report.md`; receipts are under `receipts/`.

The evidence-comment GIF is a short excerpt of the recorded Linux flow; the full MP4 is on the pull request's `proof-media` branch, not in `main`.
