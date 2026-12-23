# Google Play store material for 1.0.3

Paste-ready and answer-sheet text for the Google Play 1.0.3 listing and review. The app's id on Google Play is `com.buwiz.forms`. Nothing here is submitted by a machine.

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.3 tag after the version cut.
2. Publish the updated privacy policy page at `https://forms.buwiz.com/privacy` from `PRIVACY_POLICY.md`, and check the website's home page: it carries the disclaimer of `listing.md` and names the same number of forms, does not say "eBIRForms", does not call the app, its rules or its checks "official", and says nothing that differs from the listing or `app-content.md`. Leave the Website field in Play Console empty until then. This repository publishes neither page.
3. Before submission, the filing service asks the BIR's server over HTTPS only. When that is live, change step 4 of the policy's section 3, publish it, and answer Yes to encryption in transit (`data-safety.md`).
4. Create the app in Play Console with the values in `app-content.md`, last table. Its package name `com.buwiz.forms` can never be changed afterwards.
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
5. Prepare and try the review account on the final build. On the staff page it holds the row 111-111-114, marked "Test TIN", with its name, taxpayer type, address, ZIP code, RDO, line of business, phone and email. An account holds no more than that, so the form still asks each reviewer whether taxes were withheld and whether the agent is private or government. Follow `review-notes.md` from the first screen to the practice message, use the code a second time and on a second device, and paste the notes only after that.
6. Enter the app name `Buwiz Forms`, icon, pictures, the listing text, the What's New text, reviewer notes, the declarations and store settings in `app-content.md`, Data safety answers, content-rating answers and target-audience answers in Play Console. No icon, screenshot or feature graphic shows the BIR's seal or logo, so no picture shows the top of a printed form.
7. Answer user-generated content from `content-rating.md`: No to posting or sending content, Yes where the form asks whether one person's details are shown to another. A live share shows the other account the TIN and registered name and lets it read the profile details synced for the TIN; a request shows an email address.
=======
5. Prepare and try the review account on the final build. On the staff page it holds the row 111-111-114, marked "Test TIN", with its name, taxpayer type, address, ZIP code, RDO, line of business, phone and email. An account holds no more than that, so the form still asks each reviewer whether taxes were withheld and whether the agent is private or government. Mail is on for the review account and holds three test letters; until then the notes must not be used, because they name it. Follow `review-notes.md` from the first screen to the practice message and into Mail, use the code a second time and on a second device, and paste the notes only after that. The listing and the What's New text do not name Mail while only the review account has it; they get their sentence in a change of their own once it is on for everybody.
6. Enter the app name `Buwiz Forms`, icon, pictures, the listing text, the What's New text, reviewer notes, the declarations and store settings in `app-content.md`, Data safety answers, content-rating answers and target-audience answers in Play Console. No icon, screenshot or feature graphic shows the BIR's seal or logo, so no picture shows the top of a printed form.
7. Answer user-generated content from `content-rating.md`: No to posting or sending content, Yes where the form asks whether one person's details are shown to another. A live share shows the other account the TIN and registered name and lets it read the profile details synced for the TIN, and the TIN's letters once the owner allows that; a request shows an email address.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
8. Upload/release the signed bundle. This job never opens Play Console and never presses release.

## Files

- `listing.md` — app name, short description and full description. The full description opens with the disclaimer and ends with the BIR pages the forms, rules and deadlines come from.
- `whats-new.md` — paste-ready `What's new in this version` text within Google Play's 500-character limit; this is where the 1.0.3 news goes.
- `review-notes.md` — reviewer notes with the 1.0.3 screen names and the practice account's behavior, in full and in 500 characters.
- `app-content.md` — the other declarations (ads, government apps, financial features, health and more), the category and contact details, and the values for creating the app.
- `data-safety.md` — Data safety answer sheet for the owner.
- `content-rating.md` — factual IARC answer sheet, updated for limited account sharing.
- `target-audience.md` — factual target-audience answer sheet.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.3 claims.

Owner-only inputs not in these files: Play Console test-account provisioning with its fixed sign-in code and its reserved test TIN, the developer account's own fields, screenshots and feature graphic, final console attestations and read-backs, exact server-side Data safety confirmations, countries/pricing, the signed `.aab`, and the actual Play Console upload/release.

The audit base is named in `claim-audit.md`.
