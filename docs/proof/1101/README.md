# PR #1101 iOS lock relaunch recipe proof

Evidence only; this branch is never merged.

`before-failure.png` is the pre-fix failure at #1069 `a249eec5`: after the real kill/relaunch and PIN unlock the old recipe waited for the killed in-memory `form-page` while the app was at Home.

The after images and `unlock-reopen.gif` are from the amended recipe at `6645df2e`: lock page first, same-account Home after the owner PIN, Filings, then the saved 2551Q draft reopened with Amended Yes still checked. `full-run.mp4` is the complete third green run; the two required unrecorded green runs are `report-iphone-1.md` and `report-iphone-2.md`.
