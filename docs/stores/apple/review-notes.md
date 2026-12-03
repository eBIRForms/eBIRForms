# Apple reviewer notes for 1.0.0

Paste-ready review notes. They intentionally contain no real email code, password, PIN or taxpayer identity.

## Notes for App Review

Sign in with the review account email address and the six-digit sign-in code supplied in App Store Connect's sign-in information fields. For security, the code is only in those App Store Connect fields and is not repeated here.

On the first screen, choose **Continue with email**, enter the review account email address, then enter the six-digit code from the sign-in information. The screens are **Enter your email** and **Check your email**.

After sign-in, set any four-digit device PIN twice on **Set a PIN for this device** and press **Done**. This PIN is only for the app on the review device. Later opens show **Unlock eBIRForms**; enter the same PIN there. **Forgot PIN?** and **Not you? Sign out** are also on that page. Today **Forgot PIN?** only shows **PIN reset is not available yet. Try again later.** There is no email reset.

For first-run setup, choose **Just me or my business** and create a taxpayer with invented review values. Do not use a real TIN or real taxpayer identity. You can open a form, type invented values, use Check, Save draft and Print preview.

**Queue is the app's real filing action.** The review account is a practice account. In this build the app itself treats its queued send as a dry run before any relay request: no return or ticket is sent to Buwiz's sending service and nothing reaches the BIR. When the worker finishes, the reviewer sees **Test send: not filed. Nothing reached the BIR.** That dry-run outcome is correct for the review account: it proves Queue reaches the filing worker while protecting the review account from filing anything real. Please do not treat it as a crash or as a broken button.

The first screen's tagline is **Prepare, file and print your BIR returns.** The app does not ask the reviewer to use production taxpayer data, and no real filing is expected during review.

## Internal release blocker, not part of the paste text

At audited main `e0fea340`, a practice/review account is forced into a client-side dry run before any relay request (`crates/bir-core/src/transport.rs:474-484`, `crates/bir-core/src/transport.rs:657-660`). These notes describe that behaviour. If server-refusal behaviour lands before the release cut, re-audit the release and update this paragraph before pasting.
