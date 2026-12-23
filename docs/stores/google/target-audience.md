# Google Play target-audience answers for 1.0.3

Play Console asks who the app is for and, for child-directed or mixed audiences, the Families-policy questions. Buwiz Forms is a tax-filing application for adults preparing personal and business Philippine BIR returns; nothing in it is directed at children. The live form in Play Console is the authority. Where the repository cannot prove an answer the row says UNPROVEN and what would prove it; nothing here guesses a legal answer.

## Factual answers

| Question | Answer for Buwiz Forms | Basis |
|---|---|---|
| Target age groups | Adults only (the highest age band the form offers, typically 18 and over) | The app prepares and files personal and business tax returns; every screen is forms, validation, filing status, calendar and account/settings: `nsh/screens/`. Nothing is designed for children: no child-oriented artwork, characters, games or simple-user content exists anywhere in the repository. |
| Is the app designed for children, or for children and adults (mixed)? | No | Same basis: the content is tax preparation and filing; the listing (`docs/stores/google/listing.md`) speaks of tax returns and of what filing them needs: an account, an approved TIN and a mailbox for receipts. Nothing in it is aimed at children. |
| Families-policy follow-ups (child-directed ads, child data, child content) | Not applicable — they appear only when a child audience is selected | Follows from the row above. UNPROVEN phrasing: if the live form asks a mixed-audience question anyway, answer factually that no content targets children and confirm the saved page reads back that way. |
| Store presence / appeal to children check | Nothing child-appealing in the listing | The listing text (`docs/stores/google/listing.md`) speaks of tax returns and of what filing them needs: an account, an approved TIN and a mailbox for receipts; the screenshots are the app's own business screens (`agent-recipes/e2e/store-*`). |
| Data practices for the audience questions | Consistent with the data-safety sheet | `docs/stores/google/data-safety.md`: tax data is collected for filing; no advertising, no analytics, no sale. |

## Owner confirmations

- OWNER: the legal statement that the app is not child-directed under Google's Families policy is the owner's attestation in Play Console; the repository can only show that nothing child-directed exists in the product, not certify a legal classification.
- OWNER: `app-content.md` has the answer for Play's financial-features declaration. If a billing relationship with Buwiz exists outside the app, confirm that it still holds.

Do not paste this file wholesale into Play Console. Answer the exact live questions, save the page, reload it, and read the answers back as issue #560 requires.
