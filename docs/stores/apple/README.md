# Apple store material for 1.0.3

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.3 tag after the version cut.
2. Publish the updated privacy policy page at `https://ebirforms.buwiz.com/privacy` from `PRIVACY_POLICY.md`; this repository does not publish it.
3. Enter the app name `Buwiz Forms`, listing text, reviewer notes, privacy-policy URL, age-rating answers and App Privacy answers in App Store Connect.
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it.
=======
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it, and the TIN's letters once the owner allows that.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
5. Submit the apps for review. This job never opens App Store Connect and never presses Submit.

## Files

- `listing.md` — app name, paste-ready promotional text, description and keywords for the iPhone, iPad and Mac listings. It covers account sync, optional photo/PDF verification and sharing.
- `whats-new.md` — paste-ready iPhone/iPad and Mac `What's New in Version 1.0.3` texts, within Apple's 4,000-character limit.
- `review-notes-plain.txt` — paste-ready reviewer notes, with no real sign-in code or taxpayer identity.
- `review-notes.md` — the same notes with a short explanation of the plain-text file.
- `privacy-answers.md` — App Privacy answer sheet beside the privacy manifest.
- `age-rating.md` — factual age-rating answer sheet, updated for limited account sharing.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.3 claims.

Owner-only inputs not in these files: App Store Connect test-account provisioning with its fixed sign-in code and its reserved test TIN 111-111-114, prepared and tried on the final build as step 5 of `docs/stores/google/README.md` says, screenshots, exact server-side App Privacy confirmations, the signed builds, and the actual App Store Connect submission.

The audit base is `origin/main` `0ae09c840154048c678e1446f41a3c38cf501ec3`.
