# Draft evidence comment for #1070 — not posted

The final AFTER pictures and recordings are now present. Do not post before the conductor has read this draft and the pull request's head has the same tree.

Privacy guard for the public comment: do not use any image or sentence showing the recovery key, “Client sign-in” on the owner PIN page, a bare first-run setup page, or an older-data page acting beneath/beside the owner PIN page. The raw before pictures in `raw/` stay on this proof branch only. The Add-row refusal image is allowed because it is the defect being fixed: the offer is shown before owner proof and its main button cannot work.

## Public comment draft

Part of #1067. Part of #524.

A verified older-data credential may add only that verified older data into the account it belongs to. Everything else in the account still requires the owner's normal unlock.

| Row | Before | After |
|---|---|---|
| **Add them to this account** | ![Before: Add is refused](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/before/macos-add-refused.png)<br>The older-data offer appears before the owner has unlocked the account. Choosing **Add them to this account** answers: “Sign in to Buwiz before using eBIRForms.” | ![After: owner unlock first](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-add-owner-first.png)<br>![After: the offer returns](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-add-offer.png)<br>![After: Home has the added taxpayers](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-add-home.png)<br>The owner page comes first and alone. After the right PIN the offer appears, Add succeeds, and Home lists the added taxpayers at once. |
| **Add them to this account on iPhone** | ![Before: Add is refused on iPhone](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/before/iphone-add-refused.png)<br>The same refusal appears before owner proof. | ![After: owner unlock first on iPhone](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/iphone-add-owner-first.png)<br>![After: the offer returns on iPhone](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/iphone-add-offer.png)<br>![After: Home has the added taxpayers on iPhone](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/iphone-add-home.png)<br>The same order is fixed on the phone: owner proof, offer, Add, then the full Home list at once. |
| **Add twice** | ![Before: the second Add is refused](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/before/macos-second-add-refused.png)<br>A repeated older-data offer is also shown before owner proof, and its Add answers: “Sign in to Buwiz before using eBIRForms.” | ![After: second Add adds nothing](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-second-add.png)<br>After owner proof, adding the same older data again adds nothing and says so: “Nothing was restored, kept, or skipped.” |
| **Lock while an older-data page is up** | — | ![After: lock returns to owner unlock](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-lock-owner.png)<br>![After: unlock returns to the offer](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-lock-offer.png)<br>Locking the window shows the owner page first. After the right PIN, the older-data page is back. |
| **Lock key on an older-data page** | — | ![After: Lock key returns to owner unlock](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-lock-key-owner.png)<br>![After: unlock returns to the offer](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-lock-key-offer.png)<br>The Lock key shows the owner page first. After the right PIN, the older-data page is back. |
| **First run after a claim** | — | ![After: first run after a claim](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-first-run.png)<br>After owner proof, the first-run question appears before Home: “Who will use eBIRForms on this computer?” |
| **Upgrade before any owner PIN exists** | — | ![After: unchanged upgrade path](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-upgrade-home.png)<br>Unchanged: the first upgrade path still works. |

### Recordings of the fixed Add path

macOS:

![Fixed Add path on macOS](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/macos-add-flow.gif)

[Full macOS recording](https://github.com/eBIRForms/eBIRForms/blob/proof-media/1070-first-claim/gate-final/after/macos-add-flow.mp4)

iPhone:

![Fixed Add path on iPhone](https://github.com/eBIRForms/eBIRForms/raw/proof-media/1070-first-claim/gate-final/after/iphone-add-flow.gif)

[Full iPhone recording](https://github.com/eBIRForms/eBIRForms/blob/proof-media/1070-first-claim/gate-final/after/iphone-add-flow.mp4)

## Evidence notes for the conductor, not for the public comment

- BEFORE tree: `ec0c208bba0e6f6af24747d55759fa03a93504cd`.
- macOS/iPhone BEFORE captures were driven by gpui-agent with loopback mock accounts, no sign-in bypass, dry-run/no-send settings, scratch devices and invented data.
- `before/macos-add-refused.png` and `before/iphone-add-refused.png` are the exact owner-PIN-first Add refusal the conductor named as the public BEFORE.
- Every BEFORE picture currently copied here was taken on main `ec0c208bba0e6f6af24747d55759fa03a93504cd`. Main has since moved to `22606dda`; the Add refusal is unchanged by #1120, so the BEFORE evidence remains valid.
- `before-REPORT.md` and `before-matrix.json` preserve the local machine report. The report's earlier wording calls the owner-PIN-first construction “superseded”; for the comment it is now the correct public BEFORE per the conductor's steer.
- Rehearsal on `c139f3b9ff78da41a5536513e38afe9d414b85d5` was preparation only and is superseded.
- Final AFTER pictures and recordings were captured on exact head `2c88f1608aaad3fb053737608d747ad6409afc2c`, tree `c831655d66b4bf40d4b83fc8d620ceed2c51a66f`.
- `after-REPORT.md`, `after-matrix.json`, `after-privacy-review.md`, and `after-media-sha256.txt` preserve the final capture report, outcomes, privacy review, and media hashes.
- The final captures used gpui-agent through informal local evidence harnesses, not formal committed row recipes: `after_offer_harness.py`, `secondadd_harness.py`, `after_lock_harness.py`, `before_harness.py`, `row1_ownerpin_harness.py`, `sign-up-save-only-macos.wants`, and `sign-up-save-only-phone.json`. They indirectly invoke committed recipes `agent-recipes/e2e/sign-in-mock-fresh.wants` and `agent-recipes/e2e/setup-start.wants`.
- Both GIFs are under 10 seconds and under 8 MB. The selected PNG/GIF frames were privacy-reviewed; the full MP4s remain proof recordings of the complete harness flow.
- Pre3 redrive `99b378203571fff76b1f8e7a7f4c7754ff3678a2` confirmed every pictured page/wording unchanged except `macos-add-home.png`; that one picture was retaken on pre3 because the dynamic greeting changed from “Good morning” to “Good afternoon” and the immediate capture still had the transient restore toast. The replacement is the post-relaunch Home view from the same pre3 Add run; immediate-Home taxpayer membership still passed semantically. Pre3 differs from the final pull-request tree only in test fixtures/e2e files, not app source.
