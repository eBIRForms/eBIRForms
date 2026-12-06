# Microsoft Store reviewer notes for 1.0.0

Paste-ready review notes. They intentionally contain no real email code, password, PIN or taxpayer identity. Every sentence here is re-audited against the app at the release cut, before the notes are pasted into the store listing.

Sign in with the review account email address and the six-digit sign-in code supplied in Partner Center's test-account fields. For security, the code is only in those fields and is not repeated here.

On the first screen, choose **Continue with email**, enter the review account email address, then enter the six-digit code. The screens are **Enter your email** and **Check your email**.

After sign-in, set any four-digit device PIN twice on **Set a PIN for this device** and press **Done**. This PIN is only for the app on the review device. Later opens show **Unlock eBIRForms**; enter the same PIN there. Windows Hello may also be offered on hardware that has it, but it is not required for review: the PIN remains the fallback. **Forgot PIN?** and **Not you? Sign out** are also on that page. If the PIN is forgotten, choose **Forgot PIN?** on that page. Windows Hello is asked first. If it passes in the same app run as the email sign-in, that one sign-in permits exactly this one reset and **Set a PIN for this device** opens with no email involved. Otherwise — Windows Hello is cancelled, fails or is unavailable, or the app was restarted since the sign-in — the app emails a 6-digit reset code to the review account's email address, and entering it on the same page opens **Set a PIN for this device**. Either way the new PIN then opens the app directly — it is not asked for again — and no fresh sign-in is needed.

For first-run setup, choose **Just me or my business** and create a taxpayer with invented review values. Do not use a real TIN or real taxpayer identity. You can open a form, type invented values (the form saves them automatically), use **Check** and **Print preview**.

**Queue is the app's real filing action.** The review account is a practice account. When the reviewer presses Queue, the worker asks Buwiz's sending service for its answer and the service refuses the practice account; the return is never sealed or uploaded and nothing reaches the BIR. The app shows the server's answer as the refusal: **This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.** That refusal is correct for the review account: it proves Queue reaches the filing worker while protecting the review account from filing anything real. Please do not treat it as a crash or as a broken button.

The first screen's tagline is **Prepare, file and print your BIR returns.** The app does not ask the reviewer to use production taxpayer data, and no real filing is expected during review.
