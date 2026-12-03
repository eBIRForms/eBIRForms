# App Privacy answer sheet for 1.0.0

One answer set for iPhone, iPad and Mac. Every answer below is backed by `assets/ios/PrivacyInfo.xcprivacy` at main. Re-check the file at the release cut before publishing.

Privacy policy URL: `https://ebirforms.buwiz.com/privacy`

## Tracking

| Question | Answer | Manifest evidence |
|---|---|---|
| Does the app use data to track the person? | No | `NSPrivacyTracking` is false at `assets/ios/PrivacyInfo.xcprivacy:30-33`; every collected type has tracking false. |

## Data types

For every type below: collected **Yes**, purpose **App Functionality**, linked to the person **Yes**, used for tracking **No**.

| App Privacy data type | Purpose | Linked | Tracking | Manifest lines |
|---|---|---:|---:|---|
| Name | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:96-107` |
| Email Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:36-47` |
| Phone Number | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:120-131` |
| Physical Address | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:108-119` |
| Other Financial Info | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:60-71` |
| User ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:48-59` |
| Device ID | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:72-83` |
| Other Diagnostic Data | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:84-95` |
| Other Data Types — the date of birth some forms carry | App Functionality | Yes | No | `assets/ios/PrivacyInfo.xcprivacy:132-143` |

## Explanatory notes for the person entering the answers

- The manifest comment names the same nine types and the same linked/not-tracking/app-functionality answers at `assets/ios/PrivacyInfo.xcprivacy:13-26`.
- Email and user id cover the Buwiz account sign-in (`assets/ios/PrivacyInfo.xcprivacy:16`).
- Name, physical address, phone number, email and date of birth are return contact/registration fields (`assets/ios/PrivacyInfo.xcprivacy:17-20`).
- Other financial info is the return while sent and the send record (`assets/ios/PrivacyInfo.xcprivacy:21-22`).
- Device ID is the app-created device id/public key registered for signing relay requests (`assets/ios/PrivacyInfo.xcprivacy:23`).
- Other diagnostic data is the relay reachability/outcome record (`assets/ios/PrivacyInfo.xcprivacy:24-26`).
- Required-reason API entries are not App Privacy collection answers; they are declared separately at `assets/ios/PrivacyInfo.xcprivacy:145-172`.

## Owner-only App Store Connect steps

1. Set the privacy policy URL to `https://ebirforms.buwiz.com/privacy` for the iOS and macOS listings.
2. Enter and publish the answers above in App Store Connect.
3. Re-check `assets/ios/PrivacyInfo.xcprivacy` on the exact v1.0.0 tag before publishing.
