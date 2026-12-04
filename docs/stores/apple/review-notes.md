# Apple reviewer notes for 1.0.0

Paste-ready review notes. They intentionally contain no real email code, password, PIN or taxpayer identity.

## Notes for App Review

Sign in with the review account email address and the six-digit sign-in code supplied in App Store Connect's sign-in information fields. For security, the code is only in those App Store Connect fields and is not repeated here.

On the first screen, choose **Continue with email**, enter the review account email address, then enter the six-digit code from the sign-in information. The screens are **Enter your email** and **Check your email**.

After sign-in, set any four-digit device PIN twice on **Set a PIN for this device** and press **Done**. This PIN is only for the app on the review device. Later opens show **Unlock eBIRForms**; enter the same PIN there. **Forgot PIN?** and **Not you? Sign out** are also on that page. If the PIN is forgotten, choose **Not you? Sign out**, sign in again with the review email address and a fresh six-digit code, then choose **Forgot PIN?** and confirm the device's owner in Apple's system prompt (Touch ID, Face ID or the device passcode where Apple offers it). That fresh email sign-in permits exactly one PIN reset; a verified device-owner proof opens **Set a PIN for this device**. Set a new PIN, then enter it to unlock. A device-owner prompt by itself never resets the PIN.

For first-run setup, choose **Just me or my business** and create a taxpayer with invented review values. Do not use a real TIN or real taxpayer identity. You can open a form, type invented values, use Check, Save draft and Print preview.

**Queue is the app's real filing action.** The review account is a practice account. When the reviewer presses Queue, the worker asks Buwiz's sending service for its answer and the service refuses the practice account; the return is never sealed or uploaded and nothing reaches the BIR. The app shows that refusal: **This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.** That refusal is correct for the review account: it proves Queue reaches the filing worker while protecting the review account from filing anything real. Please do not treat it as a crash or as a broken button.

The first screen's tagline is **Prepare, file and print your BIR returns.** The app does not ask the reviewer to use production taxpayer data, and no real filing is expected during review.

## Internal release blocker, not part of the paste text

At audited main `5ed1361b` a practice/review account's send is offered to Buwiz's sending service as a ticket probe and refused with the server's `account_practice` answer, which the app shows (`crates/bir-core/src/relay.rs:683` `practice_send_refusal`; sentence at `crates/bir-core/src/relay.rs:636`; the return is never sealed or uploaded). The paste text above already describes this behaviour: the server-refusal re-audit this section warned about is done. Re-audit again at the release cut before pasting.
