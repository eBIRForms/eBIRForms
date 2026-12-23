# App Store Connect age-rating answers for 1.0.3

Apple's age-rating form changed in 2026: it asks content questions per topic with frequency choices, plus feature questions (user content, messaging, advertising, purchases, controls). The exact live form in App Store Connect is the authority; the owner answers and attests to what is shown there. This file is the factual answer sheet a person can use, with the repository line that backs each answer. Where the repository cannot prove an answer the row says UNPROVEN and what would prove it; nothing here guesses a legal answer.

## Factual content answers

| Topic | Answer for Buwiz Forms | Basis |
|---|---|---|
| Violence of any kind (cartoon, realistic, sexualized) | None | `nsh/screens/` holds these folders: auth, base, calendar, filings, form, home, library, mail, placeholder, print, settings, taxpayer. `base` is a developer gallery of interface parts and is not a screen of the app; the others are tax-filing, navigation, settings or account screens. None of them contains violent, sexual, gambling or other restricted content. |
| Sexual content or nudity | None | No such content exists in the app or in the listing text (`docs/stores/apple/listing.md`). |
| Profanity or crude humor | None | No such content exists in the app or listing text. |
| Alcohol, tobacco, drug references | None | No such content exists in the app or listing text. |
| Gambling, simulated gambling, loot boxes or contests | None | No gambling, contest or sweepstakes feature exists anywhere in the repository. |
| Horror or fear themes | None | No such content exists in the app. |
| Medical or health information | None | The app handles tax returns, not health data; the collected data types are those in `docs/stores/apple/privacy-answers.md`. |
| Dating or relationship features | None | No such feature exists. |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
| User-generated content other users can see | Yes, limited account sharing | There are no public posts. A TIN owner can approve another account's Ask to file request; while that share is live the receiving account can see the shared TIN and registered name and prepare returns for it (`crates/bir-core/src/account_profile_sync.rs` and `nsh/screens/home/AccessRequests.tsx`). The account server also lets it read the profile details synced for the TIN, such as the address, phone, email and birth date; the 1.0.3 app does not show them. A request shows the owner the asker's email address. |
| User-to-user messaging or chat | No | No messaging feature exists; sharing carries no user-to-user messages. Mail reading is either the account's BIR-confirmation feed or the user's own BIR-confirmation mailbox over IMAP. |
=======
| User-generated content other users can see | Yes, limited account sharing | There are no public posts. A TIN owner can approve another account's Ask to file request; while that share is live the receiving account can see the shared TIN and registered name and prepare returns for it (`crates/bir-core/src/account_profile_sync.rs` and `nsh/screens/home/AccessRequests.tsx`). The account server also lets it read the profile details synced for the TIN, such as the address, phone, email and birth date; the 1.0.3 app does not show them. While the owner has "Can read mail" turned on for it on the website, that account can also read the BIR's confirmation letters of the TIN. A request shows the owner the asker's email address. |
| User-to-user messaging or chat | No | No messaging feature exists; sharing carries no user-to-user messages. Mail only shows the BIR's confirmation letters: nobody can write, answer or send there. Apart from that the app can read the user's own mailbox for BIR confirmations over IMAP. |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| Unfiltered web content / an embedded browser open to the internet | No | The app has no web view (`nsh/nsh.json` excludes `webview`); the print preview draws the return's own sheet natively (`nsh/screens/print/SheetCanvas.tsx`), and there is no browser the user can point at arbitrary pages. `openUrl` in `nsh/nsh.json:26` opens the privacy policy and similar fixed links in the system browser, which Apple's rating does not count as embedded web content — UNPROVEN phrasing: confirm against the live question's exact wording in App Store Connect. |
| Location collection or sharing | No | No location API is used anywhere in the repository (no `NSLocation` usage description exists in `nsh/nsh.json`). |
| In-app purchases or subscriptions in the app | None present in the repository | No StoreKit or purchase UI exists in the repository. Any external Buwiz account or billing relationship is an owner fact: OWNER confirms how the live form's purchase question applies to an account the app signs into but does not sell in the app. |
| Advertising or advertising content | None | The app carries no advertising; see the privacy answers in `docs/stores/apple/privacy-answers.md`. |
| Age assurance or parental-control features | None | No such feature exists; the app is a business tool not directed at children. |
| Violence/horror/etc. frequency questions | Never/none where the form offers frequency | Follows from the rows above. |

## Expected outcome

With no content in any restricted category, the factual answers support the lowest age tier the live form offers for a business application. The assigned tier is Apple's calculation from the live answers, not something this repository can prove: UNPROVEN — what proves it is the saved App Store Connect page read back after answering.

## Related answers

Privacy policy URL: `https://ebirforms.buwiz.com/privacy`.
Account deletion path: `https://ebirforms.buwiz.com/delete-account`.

Do not paste this file wholesale into App Store Connect. Answer the exact live questions, save the page, reload it, and read the answers back as issue #560 requires.
