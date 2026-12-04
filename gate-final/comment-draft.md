# Draft evidence comment for #1070 — not posted

Replace `AFTER-SHA` and every `TODO-AFTER-*` entry with the final named head's captures. Do not post before the fix is on the final tree and the conductor has read this draft.

Privacy guard for the public comment: do not use any image or sentence showing the recovery key, “Client sign-in” on the owner PIN page, a bare first-run setup page, or an older-data page acting beneath/beside the owner PIN page. The raw before pictures in `raw/` stay on this proof branch only. The Add-row refusal image is allowed because it is the defect being fixed: the offer is shown before owner proof and its main button cannot work.

## Public comment draft

Part of #1067. Part of #524.

A verified older-data credential may write only into the account room that verified offer belongs to. Everything else in the room still requires the owner's ordinary unlock.

| row | before on main | after on `AFTER-SHA` |
|---|---|---|
| Add them to this account | ![Before: Add refused](before/macos-add-refused.png) The older-data offer appears before owner proof; choosing **Add them to this account** answers “Sign in to Buwiz before using eBIRForms.” | TODO-AFTER-ADD: owner PIN page first and alone; after the right PIN the offer shows; Add succeeds; Home lists the added taxpayers at once. Under the Home picture say: “Before the fix Add was refused, so the list could not be compared.” |
| Add twice | ![Before: second Add refused](before/macos-second-add-refused.png) The second offer is also shown before owner proof; its Add answers “Sign in to Buwiz before using eBIRForms.” | TODO-AFTER-SECOND-ADD: after the owner PIN, the second Add adds nothing and says `Nothing was restored, kept, or skipped.` |
| Lock while an older-data page is up | Before evidence withheld until the fix is on main. | TODO-AFTER-LOCK: the window shows the owner PIN page; after the right PIN the older-data page is back. |
| Lock key on an older-data page | Before evidence withheld until the fix is on main. | TODO-AFTER-LOCK-KEY: the Lock key opens the owner PIN page instead of leaving the older-data page in front. |
| First run after a claim | Before evidence withheld until the fix is on main. | TODO-AFTER-FIRST-RUN: the first-run pages appear only after the owner proof. |
| Upgrade with no owner PIN yet | — | TODO-AFTER-UNCHANGED-NO-PIN: one picture captioned “Unchanged: the first upgrade path still works.” |

One recording of the final after flow: TODO-AFTER-RECORDING.

iPhone evidence follows the same rows at the phone size: TODO-AFTER-IPHONE-LINKS.

## Evidence notes for the conductor, not for the public comment

- BEFORE tree: `ec0c208bba0e6f6af24747d55759fa03a93504cd`.
- macOS/iPhone captures were driven by gpui-agent with loopback mock accounts, no sign-in bypass, dry-run/no-send settings, scratch devices and invented data.
- `before/macos-add-refused.png` and `before/iphone-add-refused.png` are the exact owner-PIN-first Add refusal the conductor named as the public BEFORE.
- `before-REPORT.md` and `before-matrix.json` preserve the local machine report. The report's earlier wording calls the owner-PIN-first construction “superseded”; for the comment it is now the correct public BEFORE per the conductor's steer.
- No final AFTER capture is in this draft yet. Rehearsal on `c139f3b9ff78da41a5536513e38afe9d414b85d5` is preparation only; final pictures wait for the named head.
