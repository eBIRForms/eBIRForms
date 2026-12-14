# Apple store material for 1.0.2

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.2 tag after the version cut.
2. Publish the updated privacy policy page at `https://ebirforms.buwiz.com/privacy` from `PRIVACY_POLICY.md`; this repository does not publish it.
3. Enter the app name `Buwiz Forms`, listing text, reviewer notes, privacy-policy URL, age-rating answers and App Privacy answers in App Store Connect.
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose shared profile details.
5. Submit the apps for review. This job never opens App Store Connect and never presses Submit.

## Files

- `listing.md` — app name, paste-ready promotional text, description and keywords for the iPhone, iPad and Mac listings. It covers account sync, optional photo/PDF verification, sharing, the Buwiz confirmation address and the optional copy.
- `whats-new.md` — paste-ready iPhone/iPad and Mac `What's New in Version 1.0.2` texts, within Apple's 4,000-character limit.
- `review-notes-plain.txt` — paste-ready reviewer notes, with no real sign-in code or taxpayer identity.
- `review-notes.md` — the same notes with a short explanation of the plain-text file.
- `privacy-answers.md` — App Privacy answer sheet beside the privacy manifest.
- `age-rating.md` — factual age-rating answer sheet, updated for limited account sharing.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.2 claims.

Owner-only inputs not in these files: App Store Connect test-account provisioning with its fixed sign-in code and active reserved test TIN rows, screenshots, exact server-side App Privacy confirmations, the signed builds, and the actual App Store Connect submission.

The audit base is `origin/main` `be097c2218de55c633c0d4df378b4a4b86a447c7`.
