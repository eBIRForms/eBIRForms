# App Privacy answer sheet for 1.0.0

One answer set for iPhone, iPad and Mac. Every answer below is backed by `assets/ios/PrivacyInfo.xcprivacy` at main. Re-check the file at the release cut before publishing.

Privacy policy URL: `https://ebirforms.buwiz.com/privacy`

## Tracking

| Question | Answer | Manifest evidence |
|---|---|---|
| Does the app use data to track the person? | No | `NSPrivacyTracking` is false and `NSPrivacyTrackingDomains` empty at `assets/ios/PrivacyInfo.xcprivacy:34-37`; every collected type has tracking false. |

## Data types

For every type below: collected **Yes**, purpose **App Functionality**, linked to the person **Yes**, used for tracking **No**.

| App Privacy data type | Purpose | Linked | Tracking | Manifest lines |
|---|---|---:|---:|---|
| Name | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:100-111` |
| Email Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:40-51` |
| Phone Number | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:124-135` |
| Physical Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:112-123` |
| Other Financial Info | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:64-75` |
| User ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:52-63` |
| Device ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:76-87` |
| Other Diagnostic Data | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:88-99` |
| Photos or Videos — the TIN verification photos: TIN ID, government ID or Form 2303, and a selfie | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:136-147` |
| Other User Content — the verification papers themselves, also as PDF files | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:148-159` |
| Other Data Types — the date of birth some forms carry | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:160-171` |

## Explanatory notes for the person entering the answers

- The manifest comment names the same eleven types and the same linked/not-tracking/app-functionality answers at `assets/ios/PrivacyInfo.xcprivacy:13-30`.
- Email and user id cover the Buwiz account sign-in (`assets/ios/PrivacyInfo.xcprivacy:17`).
- Name, physical address, phone number, email and date of birth are return contact/registration fields (`assets/ios/PrivacyInfo.xcprivacy:18-21`).
- Other financial info is the return while sent and the send record (`assets/ios/PrivacyInfo.xcprivacy:22-23`).
- Device ID is the app-created device id/public key registered for signing relay requests (`assets/ios/PrivacyInfo.xcprivacy:24`).
- Other diagnostic data is the relay reachability/outcome record (`assets/ios/PrivacyInfo.xcprivacy:25-27`).
- Photos or videos and other user content are the papers sent to verify a TIN (`assets/ios/PrivacyInfo.xcprivacy:28-30`). The person chooses to take or pick them; the app keeps them in memory only until they are sent. The Buwiz account server stores them encrypted, only Buwiz staff look at them, no face recognition or matching runs on the selfie, and they are deleted as `PRIVACY_POLICY.md` section 1 says.
- Required-reason API entries are not App Privacy collection answers; they are declared separately at `assets/ios/PrivacyInfo.xcprivacy:173-200`.

## Owner-only App Store Connect steps

1. Set the privacy policy URL to `https://ebirforms.buwiz.com/privacy` for the iOS and macOS listings.
2. Enter and publish the answers above in App Store Connect.
3. Re-check `assets/ios/PrivacyInfo.xcprivacy` on the exact v1.0.0 tag before publishing.
