# Apple reviewer notes for 1.0.0

Paste-ready review notes. They intentionally contain no real email code, password, PIN or taxpayer identity.

## Notes for App Review

Sign in with the review account email address and the six-digit sign-in code supplied in App Store Connect's sign-in information fields. For security, the code is only in those App Store Connect fields and is not repeated here.

On the first screen, choose **Continue with email**, enter the review account email address, then enter the six-digit code from the sign-in information. The screens are **Enter your email** and **Check your email**.

After sign-in, set any four-digit device PIN twice on **Set a PIN for this device** and press **Done**. This PIN is only for the app on the review device. Later opens show **Unlock eBIRForms**; enter the same PIN there. **Forgot PIN?** and **Not you? Sign out** are also on that page. Today **Forgot PIN?** only shows **PIN reset is not available yet. Try again later.** There is no email reset.

For first-run setup, choose **Just me or my business** and create a taxpayer with invented review values. Do not use a real TIN or real taxpayer identity. You can open a form, type invented values, use Check, Save draft and Print preview.

**Queue is the app's real filing action.** For the review account, the Buwiz server is expected to refuse permission before any real return is filed. The reviewer sees **This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.** That refusal is the correct review outcome: it proves Queue uses the normal filing path while protecting the review account from filing anything real. Please do not treat that refusal as a crash or as a broken button.

The first screen's tagline is **Prepare, file and print your BIR returns.** The app does not ask the reviewer to use production taxpayer data, and no real filing is expected during review.

## Internal release blocker, not part of the paste text

At audited main `7b426ced`, a practice/review account is still forced into a client-side dry run before any relay request (`crates/bir-core/src/transport.rs:474-484`, `crates/bir-core/src/transport.rs:657-660`). Pull request #883 is still changing that to the server-refusal behaviour. Until #883 is merged and the release cut is re-audited, these notes must **not** be pasted.
