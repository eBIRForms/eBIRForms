# Apple reviewer notes for 1.0.3

Use `review-notes-plain.txt` for the paste-ready App Review text. It contains the same notes without Markdown.

## Paste-ready source

Review account
Use the review account email address and six-digit sign-in code supplied in App Store Connect's sign-in information fields. For security, they are only in those fields and are not repeated here.

This practice account is only for App Review. Please do not use it outside review.

Buwiz Forms is a tax-preparation and filing app for Philippine BIR returns. The first screen is "Prepare, file and print your BIR returns." Choose "Continue with email", enter the review email on "Enter your email", then enter the six-digit code on "Check your email". No sign-in email is sent for the review account, and the code can be used again. On "Set a PIN for this device", enter any 4-digit PIN twice and choose "Done". If "Unlock faster next time" appears, choose "Not now". When the app asks who will use Buwiz Forms, choose "Just me or my business". "New tax profile" opens: enter the made-up TIN 000-123-453 (a TIN with a wrong check digit is refused) and an invented registered name, then choose "Create taxpayer". If "Unlock Buwiz Forms" appears later, enter your PIN. Use invented taxpayer values only.

For filing practice, the review account also carries Buwiz's reserved test TIN 111-111-114, marked "Test TIN". Open it on Home, then choose the "Forms" tab on its own page (on iPhone and iPad, not the "Forms" button at the bottom of the screen). If the page shows "Choose taxpayer type", choose a type, save it and go back to the "Forms" tab. Add this year, choose "Choose forms", tick form 1601C and choose "Save forms". Choose "New return", keep the current month and choose "Open form". Type invented values (the form saves them automatically), use "Check" and "Print preview", and answer what "Check" lists until it says "No problems found." Then press "Queue". If "Queue this return?" appears, choose "Continue". Queue starts the filing path, but this practice account is refused before the return is sealed or sent anywhere; nothing reaches the BIR. After that refusal the app makes the return a draft again and shows "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR." "Cancel queue" can also make a queued return a draft before that refusal. For the made-up taxpayer, Queue first asks for what is missing, then says "This TIN is not activated". This is expected for the review account.

"Verify this TIN" is the optional last part of "New tax profile" and Buwiz's own check of who may file for a TIN. Please skip it. On Mac, clicking a paper tile offers "Use my phone" and "Choose files". On iPhone and iPad, tapping a paper tile opens the camera when one is available; if no camera is available, the system file/photo picker opens. A paper you add stays on the device until you choose "Create and verify"; with only some of the papers added, remove them to create the taxpayer. On the practice account Buwiz refuses "Create and verify" and "Use my phone", and the app shows "This is a practice account: Buwiz never reviews its papers." No real ID, selfie or papers are needed, and nothing is reviewed. This refusal is expected for the review account.
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
=======

"Mail" shows the letters in which the BIR confirms by email that it received a return, for each TIN that Buwiz has verified for the person. On iPhone and iPad it is the last button in the bar at the bottom of the screen; on Mac it is in the menu on the left. In this practice account it holds three test letters that Buwiz made; open one to read it. Each says "Test letter, not from the BIR". Mail only shows letters: nobody can write, answer, send or delete there, and people cannot write to each other. At the moment only this practice account has Mail, so that you can see it. Buwiz plans to turn it on for everybody else after this version is in the App Store.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03

The practice account carries no real taxpayer and files nothing.
