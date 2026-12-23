# Google Play app content and store settings for 1.0.3

Play Console asks for these declarations under App content, and for a category and contact details in the store settings. The live form is the authority: where it words a question differently, answer the question it asks. The owner answers and attests; a row marked OWNER is a statement only the owner can make.

## Declarations

| Declaration | Answer | Basis |
|---|---|---|
| Privacy policy | `https://forms.buwiz.com/privacy`, entered once the live page shows the same text as `PRIVACY_POLICY.md` | The app opens the same page from Settings, General, Privacy policy. |
| Ads | No, the app contains no ads | The app carries no advertising and no advertising library; `PRIVACY_POLICY.md`, "In short". |
| Advertising ID | No, the app does not use one | A store bundle may ask only for the permissions in `STORE_PERMISSIONS` (`scripts/android_bundle.py`). The advertising ID permission is not among them. |
| Sign-in details (app access) | All of the app is restricted: it opens only after signing in to a Buwiz account. In the form, choose the answer for "all or some functionality is restricted" | `review-notes.md` holds the instructions. The email address and the code go only into Play Console's own fields. |
| Government apps | No, the app is not made by a government or on its behalf | OWNER. The publisher is Goldcoders Corp. (`PRIVACY_POLICY.md`), and the full description opens with the same statement; the owner confirms that it is a private company. If Google asks on what basis the app files returns with the BIR, the owner answers with the facts and with any paper of the BIR that exists. Never claim an approval without a paper that shows it. |
| Financial features | "My app doesn't provide any financial features" | OWNER. The app prepares, prints and files tax returns. It moves and holds no money, lends nothing, sells no insurance, trades nothing and gives no advice. Google's list has no entry for tax returns. If the live form asks about them, choose "Other" and write: "Prepares and files tax returns. No payments, loans, trading or advice." |
| Health apps | "My app doesn't provide any health features" | Google asks every developer. No health feature or health data exists in the app. |
| News apps | No | The app shows no news. |
| Sensitive permissions | None to declare | The same list in `scripts/android_bundle.py`. |
| Target audience, content rating, data safety | See `target-audience.md`, `content-rating.md` and `data-safety.md` | |

## Store settings

| Field | Value |
|---|---|
| App or game | App |
| Category | Finance; Google names taxes among its examples for this category |
| Contact email | support@buwiz.com |
| Website | `https://forms.buwiz.com`, entered once its home page carries the disclaimer of `listing.md` and names the same number of forms |
| Phone | Leave empty; Google does not require it here. The developer account has a phone field of its own |
| Tags | Up to five from the live list, only ones about taxes, accounting or documents. None about government, banking, loans or investing |

## When the app is created in Play Console

| Field | Value |
|---|---|
| App name | Buwiz Forms |
| Package name | `com.buwiz.forms`; it can never be changed afterwards |
| Default language | English (United States) |
| Free or paid | OWNER |
| Contact email | support@buwiz.com |
| Developer Program Policies, US export laws, Play App Signing terms | OWNER; `docs/stores/export-compliance.md` has the facts on encryption |
