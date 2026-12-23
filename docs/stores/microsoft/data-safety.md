# Microsoft Store privacy/data answers

> **When to apply these answers.** Only with the 1.0.3 store build, which contains account sync, verification, sharing and the Buwiz confirmation address, and only once the live policy at `https://ebirforms.buwiz.com/privacy` describes those features. Publishing that page is the owner's step. Until both are true, keep the answers of the build that is live.

Microsoft's exact Partner Center questions are account-specific. Answer them consistently with this sheet and `PRIVACY_POLICY.md`; do not invent answers in the store UI.

| Topic | Answer |
|---|---|
| Privacy policy URL | `https://ebirforms.buwiz.com/privacy` |
| Personal data collected | Yes: account email and account/user id; device install id/public key/platform/name; taxpayer name, TIN, address, phone, email and return contents when entered or filed; tax-profile registration details synced to the account; optional birth date on forms/profiles that carry it; BIR confirmations and the optional confirmation-copy address; the papers sent to verify a TIN (photos or PDF files of a TIN ID, Form 2303, government ID, National ID or proof that the person can act for a business, and a selfie), optional for the app and required to verify a TIN |
| Diagnostics | Other diagnostic data is collected for app functionality, linked pseudonymously, and not used for tracking: the relay reachability/outcome record (times, outcome, failure class, app/version and daily rotating pseudonyms). The app has no analytics, advertising, crash reporting or remote logging; local diagnostic logs stay on the device unless the user copies them out. |
| Data shared for advertising | No |
| Data visible to other accounts | Yes, only limited owner-controlled TIN sharing: no public posts or chat. A TIN owner can invite another account or approve its Ask to file request; while the share is live the receiving account can see the shared TIN and registered name |
| Tracking/profiling | No |
| Data sale | No |
| Encryption in transit | Yes for the app's Buwiz account/relay connections; the BIR lookup's possible plain-HTTP fallback is disclosed in `PRIVACY_POLICY.md` and is inside the filing protocol, not a general app data sync |
| User deletion path | `https://ebirforms.buwiz.com/delete-account`; account deletion is server-side and owner-controlled |
| Capabilities relevant to privacy | `internetClient`; `runFullTrust` because the MSIX is a full-trust desktop application (`assets/windows/AppxManifest.xml:46-49`). The TIN verification papers need no new capability: on Windows the person picks a file through the system file dialog, which a full-trust app opens without one, or sends a photo from a phone through the hand-off link. The desktop app offers no camera (`pressTile` in `nsh/screens/taxpayer/VerificationSection.tsx` takes the camera path only on iOS and Android; the desktop dialog offers the hand-off and Choose files), so no `webcam` capability is declared |

## Data types for Microsoft's collection questions

- Name — taxpayer registration data entered in returns, synced with the account, and sent inside a filed return; the registered name is visible inside an owner-approved share
- Email address — Buwiz sign-in, profile sync, BIR confirmation address and the optional confirmation-copy address
- Physical address — taxpayer registration address entered in returns, synced with the account, and sent inside a filed return
- Phone number — taxpayer contact number entered in returns, synced with the account, and sent inside a filed return
- User ID / account id — Buwiz account session and `/me` answer
- Device ID — app-created install id, device public key, device name and platform registered with Buwiz
- Financial information — amounts and other return fields in filed tax returns, the bank and the check or reference number of a tax payment, and on the estate tax return 1801 the bank name and account number of cash in a bank
- Other data — the taxpayer identification number (TIN); optional birth date on forms/profiles that carry it, including account sync of the profile field; citizenship, civil status and the details of a spouse on the forms that ask for them; BIR confirmation mail opened in the app is account content used to show filing state
- Photos — the TIN verification photos: a TIN ID, government ID, Form 2303, National ID or proof that the person can act for a business, and a selfie. Optional for the app (a tax profile can be made without them); required to verify a TIN, which sending a return needs. The person picks them; the app keeps them only in memory, never in its own disk storage; a failed send may keep them in memory for retry. A photo sent from a phone through the hand-off link goes straight from the phone's browser to the Buwiz account server and never passes through the app. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. No computer reads or compares the selfie. No face recognition or face matching runs on the selfie, and the papers are deleted as `PRIVACY_POLICY.md` section 1 says.
- Files and documents — the same papers sent as PDF files (never the selfie). Optional for the app; required to verify a TIN. The app keeps them only in memory, never in its own disk storage; a failed send may keep them in memory for retry. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. The papers are deleted as `PRIVACY_POLICY.md` section 1 says.
