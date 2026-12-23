# Google Play store material for 1.0.3

Paste-ready and answer-sheet text for the Google Play 1.0.3 listing and review. The app's id on Google Play is `com.buwiz.forms`. Nothing here is submitted by a machine.

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.3 tag after the version cut.
2. Publish the updated privacy policy page at `https://forms.buwiz.com/privacy` from `PRIVACY_POLICY.md`; this repository does not publish it.
3. Create the app in Play Console with the values in `app-content.md`, last table. Its package name `com.buwiz.forms` can never be changed afterwards.
4. Try the review account on the final build: the code works a second time and on a second device, the practice messages in `review-notes.md` appear, and a row marked "Test TIN" is there. Paste the notes only after that.
5. Enter the app name `Buwiz Forms`, icon, pictures, the listing text, the What's New text, reviewer notes, the declarations and store settings in `app-content.md`, Data safety answers, content-rating answers and target-audience answers in Play Console.
6. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN and registered name.
7. Upload/release the signed bundle. This job never opens Play Console and never presses release.

## Files

- `listing.md` — app name, short description and full description. The full description opens with the disclaimer and ends with the BIR pages the forms, rules and deadlines come from.
- `whats-new.md` — paste-ready `What's new in this version` text within Google Play's 500-character limit; this is where the 1.0.3 news goes.
- `review-notes.md` — reviewer notes with the 1.0.3 screen names and the practice account's behavior, in full and in 500 characters.
- `app-content.md` — the other declarations (ads, government apps, financial features, health and more), the category and contact details, and the values for creating the app.
- `data-safety.md` — Data safety answer sheet for the owner.
- `content-rating.md` — factual IARC answer sheet, updated for limited account sharing.
- `target-audience.md` — factual target-audience answer sheet.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.3 claims.

Owner-only inputs not in these files: Play Console test-account provisioning with its fixed sign-in code and active reserved test TIN rows, the developer account's own fields, screenshots and feature graphic, final console attestations and read-backs, exact server-side Data safety confirmations, countries/pricing, the signed `.aab`, and the actual Play Console upload/release.

The audit base is named in `claim-audit.md`.
