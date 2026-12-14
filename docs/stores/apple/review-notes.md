# Apple reviewer notes for 1.0.2

Use `review-notes-plain.txt` for the paste-ready App Review text. It contains the same notes without Markdown.

## Paste-ready source

Review account
Use the review account email address and six-digit sign-in code supplied in App Store Connect's sign-in information fields. For security, they are only in those fields and are not repeated here.

This practice account is only for App Review. Please do not use it outside review.

Buwiz Forms is a tax-preparation and filing app for Philippine BIR returns. The first screen is "Prepare, file and print your BIR returns." Choose "Continue with email", enter the review email on "Enter your email", then enter the six-digit code on "Check your email". If the setup screen asks who will use Buwiz Forms, choose "Just me or my business". If "Set a PIN for this device" appears, enter any 4-digit PIN twice and choose "Done". If "Unlock Buwiz Forms" appears later, enter that PIN. Use invented taxpayer values only.

After sign-in, create a taxpayer with invented review values for setup. The review account also carries Buwiz's reserved test TIN rows, marked "Test TIN"; use one of those rows for filing practice (not the invented setup taxpayer, which stays unverified). Open a form, type invented values (the form saves them automatically), use Check and Print preview, and press Queue. Queue starts the filing path, but this practice account is refused before the return is sealed or sent anywhere; nothing reaches the BIR. After that refusal the app makes the return a draft again and shows "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR." Cancel queue can also make a queued return a draft before that refusal. This is expected for the review account.

In a new or unverified tax profile on Mac, "Verify this TIN" offers "Use my phone" and "Choose files". On iPhone and iPad, tapping a paper tile opens the camera when one is available; if no camera is available, the system file/photo picker opens. On the practice account, Buwiz refuses every verification write — adding papers, sending the TIN for review, or starting the phone hand-off. The app shows "This is a practice account: Buwiz never reviews its papers." No real ID, selfie or papers are needed, and nothing is reviewed. This refusal is expected for the review account.

The practice account carries no real taxpayer and files nothing.
