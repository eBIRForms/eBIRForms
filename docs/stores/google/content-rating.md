# Google Play content-rating (IARC) answers for 1.0.3

Google Play uses the same IARC questionnaire as the Microsoft Store; the questionnaire is dynamic and the live form in Play Console is the authority. The owner answers and attests to the exact questions shown. This file is the factual answer sheet, with the repository line behind each answer; where the repository cannot prove an answer the row says UNPROVEN and what would prove it. Nothing here guesses a legal answer.

## Factual content answers

| Topic | Answer for Buwiz Forms | Basis |
|---|---|---|
| App category for the first question | The closest business/finance/productivity category shown for a tax-preparation app | The app prepares, validates, prints and files BIR tax returns: `nsh/screens/form/` and the production typed forms under `crates/bir-core/src/forms/` (`mod.rs`: the form data models, ATC tables, form registry and typed form traits). |
| Violence, weapons, horror or frightening content | None | The app contains forms, validation text, calendars and account/settings screens only. |
| Sexual content or nudity | None | No such content exists in the app or listing text. |
| Profanity or crude humor | None | No such content exists in the app or listing text. |
| Alcohol, tobacco or drugs | None | No such content exists in the app or listing text. |
| Gambling | None | The app has no gambling or simulated gambling. |
| Hate, discrimination or harassment content | None | No such content exists in the app or listing text. |
| Can people post, send or exchange content (text, pictures, sound or files)? | No | The app has no posts, messages, comments or file exchange between accounts; sharing carries none. |
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
| Are one person's details shown to another person? | Yes, in limited account sharing | In the app a person can ask to file for a TIN, and its owner can answer. Neither the app nor the Buwiz account website offers an invitation to another account. While a share is live the receiving account sees the shared TIN and registered name and can prepare returns for it. The account server also lets it read the profile details synced for the TIN, such as the address, phone, email and birth date; the 1.0.3 app does not show them. A request shows the asking account's email address to the TIN's owner. OWNER: read Google's User Generated Content policy before answering Yes; the app has no button to report or block another account. |
| Chat or social interaction | No | No user-to-user messaging or social feature exists; sharing carries no messages. |
| Location collection or sharing | No precise-location feature | No location API is used; the bundle declares `INTERNET`, `POST_NOTIFICATIONS` and install-time `ACCESS_NETWORK_STATE`, never a location permission (`scripts/android_bundle.py`). |
| Internet connectivity | Yes | The app contacts Buwiz for sign-in, account/profile sync, filing and the BIR-confirmation feed. When a return is sent it also opens the connections to the BIR's servers (`PRIVACY_POLICY.md` section 3, step 4). It can read a user-chosen mailbox for BIR confirmations. |
=======
| Are one person's details shown to another person? | Yes, in limited account sharing | In the app a person can ask to file for a TIN, and its owner can answer. Neither the app nor the Buwiz account website offers an invitation to another account. While a share is live the receiving account sees the shared TIN and registered name and can prepare returns for it. The account server also lets it read the profile details synced for the TIN, such as the address, phone, email and birth date; the 1.0.3 app does not show them. While the owner has "Can read mail" turned on for it on the website, that account can also read the BIR's confirmation letters of the TIN. A request shows the asking account's email address to the TIN's owner. OWNER: read Google's User Generated Content policy before answering Yes; the app has no button to report or block another account. |
| Chat or social interaction | No | No user-to-user messaging or social feature exists; sharing carries no messages. Mail only shows the BIR's confirmation letters: nobody can write, answer or send there. |
| Location collection or sharing | No precise-location feature | No location API is used; the bundle declares `INTERNET`, `POST_NOTIFICATIONS` and install-time `ACCESS_NETWORK_STATE`, never a location permission (`scripts/android_bundle.py`). |
| Internet connectivity | Yes | The app contacts Buwiz for sign-in, account/profile sync, filing and Mail (the BIR's confirmation letters). When a return is sent it also opens the connections to the BIR's servers (`PRIVACY_POLICY.md` section 3, step 4). It can read a user-chosen mailbox for BIR confirmations. |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
| Personal or financial information | Yes, private user input connected with tax filing | Taxpayer identity and return amounts are entered by the user; nothing is filed until Queue (`crates/bir-submit/src/client.rs` seals only after the queue transition). A TIN, its registered name and the profile details synced for it can be seen by another account only inside an owner-approved share, and an email address also in a request; there is no public user content. Use `docs/stores/google/data-safety.md` for the data practices. |
| In-app purchases | None present in the repository | No purchase UI exists in the repository. Any external Buwiz account/billing fact is confirmed by the owner in Play Console: OWNER. |
| Advertising | None | The app carries no advertising; no analytics or remote logging sender exists in the repository (`crates/bir-core/src/log_files.rs` is local-only). |

## Expected outcome

With no content in any restricted category, the factual answers support the lowest/general-audience rating IARC offers for a business application. The assigned rating is IARC's calculation from the live answers: UNPROVEN — what proves it is the rating certificate Play Console shows after submission.

Do not paste this file wholesale into Play Console. Answer the exact live questions, then save and read the answers back as issue #560 requires.
