# Microsoft Store privacy/data answers

> **When to apply these answers.** Only with the first store build that contains the TIN verification feature, and only once the live policy at `https://ebirforms.buwiz.com/privacy` describes the verification photos and papers. That happens with the server deploy that carries the new policy. This sheet depends on #1222: its `PRIVACY_POLICY.md` section 1 citations point at the repo copy that #1222 updates, and #1222 merges with or after that deploy. Until both are true, keep the answers of the build that is live.

Microsoft's exact Partner Center questions are account-specific. Answer them consistently with this sheet and `PRIVACY_POLICY.md`; do not invent answers in the store UI.

| Topic | Answer |
|---|---|
| Privacy policy URL | `https://ebirforms.buwiz.com/privacy` |
| Personal data collected | Yes: account email and account/user id; device install id/public key/platform/name; taxpayer name, TIN, address, phone, email and return contents when entered or filed; optional birth date on forms that carry it; the papers sent to verify a TIN (photos or PDF files of a TIN ID, Form 2303 or government ID, and a selfie), optional for the app and required to verify a TIN |
| Diagnostics | No analytics, advertising, behavioural tracking, crash reporting or remote logging. Local diagnostic logs stay on the device unless the user copies them out. The server-side relay reachability/outcome record is a service operation record and must be confirmed by the owner against the server before any exact Partner Center declaration |
| Data shared for advertising | No |
| Tracking/profiling | No |
| Data sale | No |
| Encryption in transit | Yes for the app's Buwiz account/relay connections; the BIR lookup's possible plain-HTTP fallback is disclosed in `PRIVACY_POLICY.md` and is inside the filing protocol, not a general app data sync |
| User deletion path | `https://ebirforms.buwiz.com/delete-account`; account deletion is server-side and owner-controlled |
| Capabilities relevant to privacy | `internetClient`; `runFullTrust` because the MSIX is a full-trust desktop application (`assets/windows/AppxManifest.xml:46-49`). The TIN verification papers need no new capability: on Windows the person picks a file through the system file dialog, which a full-trust app opens without one, or sends a photo from a phone through the hand-off link. The desktop app offers no camera (`nsh/screens/taxpayer/VerificationSection.tsx:192-197` takes the camera path only on iOS and Android; the desktop dialog offers the hand-off and Choose files, `:347`, `:349`), so no `webcam` capability is declared |

## Data types for Microsoft's collection questions

- Name — taxpayer registration data entered in returns, and sent inside a filed return
- Email address — Buwiz sign-in and BIR confirmation address
- Physical address — taxpayer registration address entered in returns, and sent inside a filed return
- Phone number — taxpayer contact number entered in returns, and sent inside a filed return
- User ID / account id — Buwiz account session and `/me` answer
- Device ID — app-created install id, device public key, device name and platform registered with Buwiz
- Financial information — amounts and other return fields in filed tax returns
- Other data — optional birth date on forms that carry it
- Photos — the TIN verification photos: a TIN ID, government ID or Form 2303, and a selfie. Optional for the app (a tax profile can be made without them); required to verify a TIN, which sending a return needs. The person picks them; the app keeps them in memory only, never on disk, until the profile is created or the draft is dropped. A photo sent from a phone through the hand-off link goes straight from the phone's browser to the Buwiz account server and never passes through the app. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. No computer reads or compares the selfie. No face recognition or face matching runs on the selfie, and the papers are deleted as `PRIVACY_POLICY.md` section 1 says.
- Files and documents — the same papers sent as PDF files (never the selfie). Optional for the app; required to verify a TIN. The app keeps them in memory only, never on disk, until the profile is created or the draft is dropped. The Buwiz account server stores them encrypted. Buwiz's own server reads the text on a TIN ID or Form 2303 automatically, to check it against what the person typed (no outside service reads them), and may approve the TIN at once when the text matches; Buwiz staff check the papers by eye. The papers are deleted as `PRIVACY_POLICY.md` section 1 says.
