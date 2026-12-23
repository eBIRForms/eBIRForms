# App Privacy answer sheet

<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
> **When to apply these answers.** Only with the 1.0.3 store build, which contains account sync, verification, sharing and the Buwiz confirmation address, and only once the live policy at `https://ebirforms.buwiz.com/privacy` describes those features. Publishing that page is the owner's step. Until both are true, keep the answers of the build that is live.
=======
> **When to apply these answers.** Only with the 1.0.3 store build, which contains account sync, verification, sharing, the Buwiz confirmation address and Mail, and only once the live policy at `https://ebirforms.buwiz.com/privacy` describes those features. Publishing that page is the owner's step. Until both are true, keep the answers of the build that is live.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03

One answer set for iPhone, iPad and Mac. Every answer below is backed by `assets/ios/PrivacyInfo.xcprivacy` at main. Re-check the file at the release cut before publishing.

Privacy policy URL: `https://ebirforms.buwiz.com/privacy`

## Tracking

| Question | Answer | Manifest evidence |
|---|---|---|
| Does the app use data to track the person? | No | `NSPrivacyTracking` is false and `NSPrivacyTrackingDomains` empty at `assets/ios/PrivacyInfo.xcprivacy:37-40`; every collected type has tracking false. |

## Data types

For every type below: collected **Yes**, purpose **App Functionality**, linked to the person **Yes**, used for tracking **No**.

| App Privacy data type | Purpose | Linked | Tracking | Manifest lines |
|---|---|---:|---:|---|
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
| Name | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:100-111` |
| Email Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:40-51` |
| Phone Number | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:124-135` |
| Physical Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:112-123` |
| Other Financial Info | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:64-75` |
| Payment Info — a bank account number in a return: the estate tax return 1801 asks for that of cash in a bank | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:172-183` |
| User ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:52-63` |
| Device ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:76-87` |
| Other Diagnostic Data | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:88-99` |
| Photos or Videos — the TIN verification photos: TIN ID, government ID, Form 2303, National ID or proof that the person can act for a business, and a selfie | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:136-147` |
| Other User Content — the verification papers themselves, also as PDF files | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:148-159` |
| Other Data Types — the TIN and the line of business or occupation, and on the forms that ask for them the date of birth, citizenship, civil status, a foreign tax number, the details of a spouse, the TINs of other people, a tax agent's accreditation number or a lawyer's roll number, and the date of death (the estate tax return 1801) | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:160-171` |
=======
| Name | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:103-114` |
| Email Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:43-54` |
| Phone Number | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:127-138` |
| Physical Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:115-126` |
| Other Financial Info | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:67-78` |
| Payment Info — a bank account number in a return: the estate tax return 1801 asks for that of cash in a bank | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:175-186` |
| User ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:55-66` |
| Device ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:79-90` |
| Other Diagnostic Data | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:91-102` |
| Photos or Videos — the TIN verification photos: TIN ID, government ID, Form 2303, National ID or proof that the person can act for a business, and a selfie | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:139-150` |
| Other User Content — the verification papers themselves, also as PDF files | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:151-162` |
| Other Data Types — the TIN and the line of business or occupation, and on the forms that ask for them the date of birth, citizenship, civil status, a foreign tax number, the details of a spouse, the TINs of other people, a tax agent's accreditation number or a lawyer's roll number, and the date of death (the estate tax return 1801) | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:163-174` |
| Emails or Text Messages — the BIR's confirmation letters that came to the Buwiz address of a verified TIN | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:187-198` |
| Product Interaction — only which of those letters the person opened | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:199-210` |
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03

## Explanatory notes for the person entering the answers

- The manifest comment names the same fourteen types and the same linked/not-tracking/app-functionality answers at `assets/ios/PrivacyInfo.xcprivacy:13-33`.
- Email and user id cover the Buwiz account sign-in (`assets/ios/PrivacyInfo.xcprivacy:17`).
- Name, physical address, phone number, email and date of birth are return contact/registration fields (`assets/ios/PrivacyInfo.xcprivacy:18-21`).
- Some forms also ask for the names and addresses of other people: a buyer, a seller, an employer, a person paid, a person who receives a gift, a company's officers. They are declared under Name and Physical Address.
- Other financial info is the return while sent and the send record, with what a form asks about a property, shares, gifts or a check; payment info is a bank account number inside a return (`assets/ios/PrivacyInfo.xcprivacy:22-23`).
- Device ID is the app-created public key registered for signing relay requests, with the id the server gives it, and the install id sent from the first sign-in request on (`assets/ios/PrivacyInfo.xcprivacy:24`).
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
- Other diagnostic data is collected for app functionality, linked pseudonymously, and not used for tracking: the relay reachability/outcome record (times, outcome, failure class, app/version and daily rotating pseudonyms). The app has no analytics, advertising, crash reporting or remote logging; local diagnostic logs stay on the device unless the user copies them out. The manifest entry is `assets/ios/PrivacyInfo.xcprivacy:25-27` and `:88-99`.
- Photos or videos and other user content are the papers sent to verify a TIN (`assets/ios/PrivacyInfo.xcprivacy:28-30`). The person chooses to take or pick them. The app does not save them with its data: it keeps them in memory until they are sent, and a failed send may keep them in memory for retry. When a paper is picked from Files on iPhone or iPad, iOS hands the app a temporary copy in the app's own storage. A photo taken in the app is sent without the place and time a camera writes into it. A photo file the person picks can still hold them and is stored as it was sent; the app does not read them, neither asks for a location nor uses one, and no location type is declared. A photo sent from a phone through the hand-off link goes straight from the phone's browser to the Buwiz account server and never passes through the app. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. No computer reads or compares the selfie. No face recognition or matching runs on it, and the papers are deleted as `PRIVACY_POLICY.md` section 1 says.
- Account sync does not add a data type: the taxpayer type, address, ZIP code, RDO code, phone, email, line of business and birth date of a tax profile are synced so they come back on the person's devices, also for the profiles that were on a device before this version. The server stores the synced detail fields encrypted; the registered and trade names are also held with the TIN verification record. PINs, authenticator secrets, device keys, mailbox passwords and sign-in tokens are not in the sync.
- Sharing does not add a data type. If a TIN owner approves another account's Ask to file request, the shared TIN and registered name are visible to the receiving account while the share is live, and the account server lets it read the profile details synced for the TIN; the 1.0.3 app does not show them. A request shows the owner the asker's email address. There are no public posts and no chat.
- The optional Buwiz confirmation copy uses an email address already covered by Email Address. Confirmation mail is not collected from the app: the BIR sends it to the account server and the app only downloads it. It is not used for tracking or advertising.
- Required-reason API entries are not App Privacy collection answers; they are declared separately at `assets/ios/PrivacyInfo.xcprivacy:185-212`.

## Owner-only App Store Connect steps

1. Check the gate at the top: the build is the 1.0.3 build with account sync, verification, sharing and the Buwiz confirmation address, and the live policy at `https://ebirforms.buwiz.com/privacy` describes those features. If either is not true yet, stop here.
=======
- Other diagnostic data is collected for app functionality, linked pseudonymously, and not used for tracking: the relay reachability/outcome record (times, outcome, failure class, app/version and daily rotating pseudonyms). The app has no analytics, advertising, crash reporting or remote logging; local diagnostic logs stay on the device unless the user copies them out. The manifest entry is `assets/ios/PrivacyInfo.xcprivacy:25-27` and `:91-102`.
- Photos or videos and other user content are the papers sent to verify a TIN (`assets/ios/PrivacyInfo.xcprivacy:28-30`). The person chooses to take or pick them. The app does not save them with its data: it keeps them in memory until they are sent, and a failed send may keep them in memory for retry. When a paper is picked from Files on iPhone or iPad, iOS hands the app a temporary copy in the app's own storage. A photo taken in the app is sent without the place and time a camera writes into it. A photo file the person picks can still hold them and is stored as it was sent; the app does not read them, neither asks for a location nor uses one, and no location type is declared. A photo sent from a phone through the hand-off link goes straight from the phone's browser to the Buwiz account server and never passes through the app. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. No computer reads or compares the selfie. No face recognition or matching runs on it, and the papers are deleted as `PRIVACY_POLICY.md` section 1 says.
- Account sync does not add a data type: the taxpayer type, address, ZIP code, RDO code, phone, email, line of business and birth date of a tax profile are synced so they come back on the person's devices, also for the profiles that were on a device before this version. The server stores the synced detail fields encrypted; the registered and trade names are also held with the TIN verification record. PINs, authenticator secrets, device keys, mailbox passwords and sign-in tokens are not in the sync.
- Sharing does not add a data type. If a TIN owner approves another account's Ask to file request, the shared TIN and registered name are visible to the receiving account while the share is live, and the account server lets it read the profile details synced for the TIN; the 1.0.3 app does not show them. While the owner has "Can read mail" turned on for that account on the website, it can also read the TIN's letters. A request shows the owner the asker's email address. There are no public posts and no chat.
- Emails or text messages are the BIR's confirmation letters that came to the Buwiz address of a verified TIN (`assets/ios/PrivacyInfo.xcprivacy:31-32`). The BIR sends them to the account server, which keeps them encrypted for at most 400 days. The app only downloads them and sends no email content itself. They are declared because Buwiz keeps them for the person and Mail shows them. They are not used for tracking or advertising.
- Product interaction is the mark for each letter the person opened, so that a letter is not shown as new again on their other devices (`assets/ios/PrivacyInfo.xcprivacy:33`). The app sends nothing else about how it is used.
- The optional Buwiz confirmation copy uses an email address already covered by Email Address.
- Required-reason API entries are not App Privacy collection answers; they are declared separately at `assets/ios/PrivacyInfo.xcprivacy:212-239`.

## Owner-only App Store Connect steps

1. Check the gate at the top: the build is the 1.0.3 build with account sync, verification, sharing, the Buwiz confirmation address and Mail, and the live policy at `https://ebirforms.buwiz.com/privacy` describes those features. If either is not true yet, stop here.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
2. Set the privacy policy URL to `https://ebirforms.buwiz.com/privacy` for the iOS and macOS listings.
3. Enter and publish the answers above in App Store Connect.
4. Re-check `assets/ios/PrivacyInfo.xcprivacy` on the exact tag of the build being published.
