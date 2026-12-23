# Microsoft Store material for 1.0.3

Paste-ready and answer-sheet text for the Microsoft Store 1.0.3 listing and review. Nothing here is submitted by a machine.

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.3 tag after the version cut.
2. Publish the updated privacy policy page at `https://ebirforms.buwiz.com/privacy` from `PRIVACY_POLICY.md`; this repository does not publish it.
3. Enter the app name `Buwiz Forms`, listing text, the exact keywords `BIR, eBIRForms, Philippines, tax, returns, filing, 2551Q`, reviewer notes, data-safety answers and age-rating answers in Partner Center.
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it.
=======
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it, and the TIN's letters once the owner allows that.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
5. Upload the package in Partner Center; Partner Center signs the Store package. This job never opens Partner Center and never presses release.

## Files

- `listing.md` — app name, short description, full description and exact Microsoft keywords. It covers account sync, optional photo/PDF verification and sharing.
- `whats-new.md` — paste-ready `What's new in this version` text within the Microsoft Store's 1,500-character limit.
- `review-notes.md` — plain-text reviewer notes within Partner Center's 2,000-character limit, using the 1.0.3 screen names and Windows practice-account verification/sharing behavior.
- `data-safety.md` — data-safety answer sheet for the owner.
- `age-rating.md` — factual age-rating answer sheet, updated for limited account sharing.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.3 claims.

Owner-only inputs not in these files: Partner Center test-account provisioning with its fixed sign-in code and its reserved test TIN 111-111-114, prepared and tried on the final build as step 5 of `docs/stores/google/README.md` says, publisher/legal/contact fields, screenshots, pricing/availability, final privacy declarations that depend on server-side retention, the `.msix` to upload, and the actual Partner Center upload/release/signing.

The audit base is `origin/main` `0ae09c840154048c678e1446f41a3c38cf501ec3`.
