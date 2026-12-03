# Microsoft Store privacy/data answers for 1.0.0

Microsoft's exact Partner Center questions are account-specific. Answer them consistently with this sheet and `PRIVACY_POLICY.md`; do not invent answers in the store UI.

| Topic | Answer |
|---|---|
| Privacy policy URL | `https://ebirforms.buwiz.com/privacy` |
| Personal data collected | Yes: account email and account/user id; device install id/public key/platform/name; taxpayer name, TIN, address, phone, email and return contents when entered or filed; optional birth date on forms that carry it |
| Diagnostics | No analytics, advertising, behavioural tracking, crash reporting or remote logging. Local diagnostic logs stay on the device unless the user copies them out. The server-side relay reachability/outcome record is a service operation record and must be confirmed by the owner against the server before any exact Partner Center declaration |
| Data shared for advertising | No |
| Tracking/profiling | No |
| Data sale | No |
| Encryption in transit | Yes for the app's Buwiz account/relay connections; the BIR lookup's possible plain-HTTP fallback is disclosed in `PRIVACY_POLICY.md` and is inside the filing protocol, not a general app data sync |
| User deletion path | `https://ebirforms.buwiz.com/delete-account`; account deletion is server-side and owner-controlled |
| Capabilities relevant to privacy | `internetClient`; `runFullTrust` because the MSIX is a full-trust desktop application |

## Data types for Microsoft's collection questions

- Name — taxpayer registration data entered in returns, and sent inside a filed return
- Email address — Buwiz sign-in and BIR confirmation address
- Physical address — taxpayer registration address entered in returns, and sent inside a filed return
- Phone number — taxpayer contact number entered in returns, and sent inside a filed return
- User ID / account id — Buwiz account session and `/me` answer
- Device ID — app-created install id, device public key, device name and platform registered with Buwiz
- Financial information — amounts and other return fields in filed tax returns
- Other data — optional birth date on forms that carry it
