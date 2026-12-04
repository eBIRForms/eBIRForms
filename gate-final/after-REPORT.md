# Final AFTER evidence — 2c88f160

Exact checkout verified before build:

- HEAD `2c88f1608aaad3fb053737608d747ad6409afc2c`
- tree `c831655d66b4bf40d4b83fc8d620ceed2c51a66f`
- clean detached checkout in the `afterc139` working copy
- isolated/reused Cargo target: `$HOME/BuwizNsh/target-1070afterc139`

Target reuse rationale: the final delta from rehearsal `c139f3b9` to `2c88f160` was TypeScript-only, the checkout evolved forward in the same working copy, and the build logs prove the runtime bundle was rebuilt as app `2c88f160`. The target was not mixed with BEFORE builds.

Method: gpui-agent drove the real macOS app and the erased/booted iPhone 17 Pro simulator. Accounts were loopback mock accounts without an auth-bypass override; runner mock mode managed `BIR_AUTH_BYPASS=0`. Filing remained dry-run/no-send. Devices/databases were scratch and all taxpayer values were invented demo data. No source edits, commits, pushes, sends, or real accounts.

## Row outcomes

1. **macOS Add owner-PIN-first — passed.** Relaunch first hit `owner-lock-pin`; the owner page was first and alone. Correct PIN `1357` revealed the migration offer. Add reached Home. Immediate and post-relaunch Home semantic checks found Juana `000123453`, legacy `111111114`, and legacy `123456788`. Selected media: `macos-add-owner-first.png`, `macos-add-offer.png`, `macos-add-home.png`, `macos-add-flow.mp4`, `macos-add-flow.gif`.
2. **iPhone Add owner-PIN-first — passed.** Same state sequence on the erased/booted iPhone 17 Pro simulator. Immediate and post-relaunch Home semantic checks found all three taxpayers. Because the narrow Home viewport requires scrolling, the selected `iphone-add-home.png` is the real post-swipe viewport showing the complete taxpayer list. Selected media: `iphone-add-owner-first.png`, `iphone-add-offer.png`, `iphone-add-home.png`, `iphone-add-flow.mp4`, `iphone-add-flow.gif`.
3. **macOS Add twice — passed.** The byte-identical older file reappeared after owner proof; the second offer appeared, the second Add reached Home, and the exact visible sentence was `Nothing was restored, kept, or skipped.` Home still showed the expected existing taxpayer rows. Selected media: `macos-second-add.png`.
4. **macOS real display sleep while offer visible — passed.** `pmset displaysleepnow`, 10 seconds, wake produced the owner PIN page (`after_lock_hit: owner-lock-pin`); correct PIN returned to the migration offer (`after_unlock_hit: migration-offer`). Selected media: `macos-lock-owner.png`, `macos-lock-offer.png`.
5. **macOS Lock key while offer visible — passed.** gpui-agent found `keymap.8.cmd-l`; Cmd+L produced the owner PIN page, and correct PIN returned to the migration offer. Selected media: `macos-lock-key-owner.png`, `macos-lock-key-offer.png`.
6. **macOS first run after a claim — passed.** The visible first-run question was `Who will use eBIRForms on this computer?` with `This decides who the admin is. Nobody can lock the others out.` Selected media: `macos-first-run.png`.
7. **macOS upgrade before any owner PIN exists — passed.** In the first half of the row-B harness, the donor room had no preconfigured owner PIN and the first Add was clicked before owner-PIN creation. Add succeeded and Home showed all three taxpayers. Selected media: `macos-upgrade-home.png`.

No iPhone lock-key row was attempted or forced; the requested final row order did not require one.

## Harnesses and recipes

The evidence harnesses are informal local harnesses copied into this output root; they are **not formal committed recipes**. Files used/preserved: `after_offer_harness.py`, `secondadd_harness.py`, `after_lock_harness.py`, `before_harness.py`, `row1_ownerpin_harness.py`, `sign-up-save-only-macos.wants`, and `sign-up-save-only-phone.json`. They indirectly invoke the committed recipes `agent-recipes/e2e/sign-in-mock-fresh.wants` and `agent-recipes/e2e/setup-start.wants`.

## Media notes

- `macos-add-flow.mp4` is the privacy-reviewed 10.1 s Add-path recording, cropped to the macOS app window and encoded as H.264 MP4.
- `iphone-add-flow.mp4` is the privacy-reviewed 9.1 s Add-path recording, encoded as H.264 MP4.
- `macos-add-flow.gif` is 8.0 s and about 254 KiB.
- `iphone-add-flow.gif` is 9.0 s and about 935 KiB.
- The complete precondition/setup recordings remain only in the local evidence row folders. The MP4s selected for the proof branch are trimmed to the Add path so they satisfy the same privacy guard as the PNGs and GIFs.
- SHA-256 values are in `media-sha256.txt`.

## Privacy review

`privacy-review.md` lists every selected PNG and GIF frame source. It confirms: no recovery key, no `Client sign-in` on the owner PIN page, no bare setup page, and no older-data page beside/beneath the owner page. The first-run question itself is included only because the instructions explicitly allow it.

## Final state

No Cargo/rustc/app/mock harness processes remained after capture. Disk was about 19 GiB free. Machine-readable outcomes are in `matrix.json`.
