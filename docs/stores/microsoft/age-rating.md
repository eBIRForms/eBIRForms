# Microsoft Store age-rating answers for 1.0.3

Microsoft uses the IARC questionnaire for the Store's age ratings. The questionnaire is dynamic: the first category answer changes the later questions, and the owner must answer and attest to the exact questions shown in Partner Center. This file is the factual answer sheet a person can use; it is not a substitute for reading the live questionnaire.

Microsoft says the rating is about the suitability of the app's content, not the age of the intended audience. Buwiz Forms is a business/tax application, but nothing in its content is restricted to adults.

## Factual content answers

| Topic | Answer for Buwiz Forms | Basis |
|---|---|---|
| App category for the first question | Choose the closest business/finance/productivity category shown for a tax-preparation app | The app prepares, validates, prints and files BIR tax returns. |
| Violence, weapons, horror or frightening content | None | The app contains forms, validation text, calendars and account/settings screens only. |
| Sexual content or nudity | None | No such content exists in the app or listing text. |
| Profanity or crude humor | None | No such content exists in the app or listing text. |
| Alcohol, tobacco or drugs | None | No such content exists in the app or listing text. |
| Gambling | None | The app has no gambling or simulated gambling. |
| Hate, discrimination or harassment content | None | No such content exists in the app or listing text. |
| User-generated content visible to other users | Yes, limited account sharing | There are no public posts. A TIN owner can approve another account's Ask to file request; while that share is live the receiving account can see the shared TIN and registered name and prepare returns for it. The account server also lets it read the profile details synced for the TIN, such as the address, phone, email and birth date; the 1.0.3 app does not show them. Mail, which could also show that account the BIR's confirmation letters of the TIN, is in the build and turned off for every account. A request shows the owner the asker's email address. |
| Chat or social interaction | No | The app has no user-to-user messaging or social feature; sharing carries no messages. The build contains Mail, turned off for every account; it only shows the BIR's confirmation letters, and nobody can write, answer or send there. |
| Location collection or sharing | No precise-location feature | No location API or GPS feature exists in the app. |
| Internet connectivity | Yes | The app contacts Buwiz for sign-in, account/profile sync and filing, contacts the BIR through the filing protocol, and can read a user-chosen mailbox for BIR confirmations. |
| Personal or financial information | Yes, private user input connected with tax filing | Taxpayer identity and return amounts are entered by the user. Nothing is filed until Queue. A TIN, its registered name and the profile details synced for it can be seen by another account only inside an owner-approved share; there is no public user content. Use the privacy answers/privacy policy for data practices. |
| In-app purchases | No in-app purchase or purchase UI is present in the repository | The owner still confirms any external account/billing facts in Partner Center. |
| Advertising | No | The app has no advertising. |

## Related answers

Privacy policy URL: `https://forms.buwiz.com/privacy`.

Account deletion path: `https://forms.buwiz.com/delete-account`.

Do not paste this file wholesale into Partner Center. Use it to answer the exact live questions, then save the page, reload it, and read the answers back as issue #560 requires.
