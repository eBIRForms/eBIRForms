# Google Play reviewer notes for 1.0.3

Paste one of the two texts into Play Console's instructions field for the review account: the full text, or the short one where the field takes no more than 500 characters. `README.md`, step 5, says what the review account must hold first.

## Full text

REVIEW ACCOUNT
Use the review account's email address and six-digit sign-in code from Play Console's test-account fields. For security, they are only in those fields and are not repeated here. This practice account is only for Google Play review. Please do not use it outside review.

WHAT THE APP IS
Buwiz Forms is an independent app. It is not a government app and does not represent the Bureau of Internal Revenue (BIR). It prepares, prints and files Philippine BIR returns. A return is filed only when the person presses Queue. The app then sends it through Buwiz to the BIR's own server, in the format the BIR requires. The BIR's heading and seal appear only on the tax form itself, in the print preview and on the printed page, because they are part of the form the BIR publishes. Buwiz Forms fills in the person's values and prints that form. The app cannot make a seal, and Buwiz does not use the seal as its own mark.

SIGNING IN
1. The first screen says "Prepare, file and print your BIR returns." Choose "Continue with email".
2. On "Enter your email", type the review email address and choose "Continue".
3. On "Check your email", type the six-digit code. The page says that a code was sent; for the review account no sign-in email is sent, so please do not wait for one.
4. On "Set a PIN for this device", type any 4-digit PIN twice and choose "Done".
5. On "Who will use Buwiz Forms on this device?", choose "Just me or my business".
6. "New tax profile" opens. Type the made-up TIN 000-123-453 (the app refuses a TIN with a wrong check digit) and an invented registered name, then choose "Create taxpayer". Please use invented values only.
"Unlock Buwiz Forms" asks for the PIN when you come back to the app. The sign-in code stays the same and can be used again, also on another device.

PREPARING AND PRINTING
The new taxpayer's "Forms" tab opens. Add a tax year, choose "Choose forms", tick form 1601C and choose "Save forms". Then choose "New return" and "Open form". Type invented values; the form saves them by itself. "Check" lists what is still missing. "Print preview" opens Android's own print screen with the finished form; Save as PDF is one of its choices.

FILING PRACTICE
The review account also carries a reserved test TIN, 111-111-114, marked "Test TIN". Use it for filing practice: open it on Home, then choose the "Forms" tab on its own page (not the "Forms" button at the bottom of the screen). If the page shows "Choose taxpayer type", choose a type, save it and go back to the "Forms" tab. Add this year and form 1601C in the same way. Choose "New return", keep the current month and choose "Open form". Answer what "Check" lists until it says "No problems found." Then choose "Queue". If "Queue this return?" appears, choose "Continue". Queue starts the filing path, but this practice account is refused before the return is sealed or sent anywhere; nothing reaches the BIR. After that refusal the app makes the return a draft again and shows "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR." If you choose "Cancel queue" before that message appears, the return becomes a draft again too. For the taxpayer you made up, Queue first asks for what is missing, such as the address, RDO, phone and email. When nothing is missing, it stops and says "This TIN is not activated". All of this is expected for the review account.

"VERIFY THIS TIN"
"Verify this TIN" is the optional last part of the "New tax profile" page you see in step 6. Please skip it: no real ID, selfie or papers are needed for this review. It is Buwiz's own check of who may file for a TIN, and the BIR has no part in it. A person can skip it and still prepare, check and print. Outside this practice account, a return can be filed only for a TIN that Buwiz has approved or that its owner has shared for filing. Pressing a paper opens the camera, or the system's file or photo picker when no camera is available. On the practice account no paper leaves the phone: the app refuses with "This is a practice account: Buwiz never reviews its papers."

<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
=======
MAIL
"Mail" is the last button in the bar at the bottom of the screen. It shows the letters in which the BIR confirms by email that it received a return, for each TIN that Buwiz has verified for the person. In this practice account it holds three test letters that Buwiz made; press one to read it. Each says "Test letter, not from the BIR". Mail only shows letters: nobody can write, answer, send or delete there, and people cannot write to each other. At the moment only this practice account has Mail, so that you can see it. Buwiz plans to turn it on for everybody else after this version is on Google Play.

>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
PRIVACY AND DELETION
On a phone, Settings is in the menu of the round account button at the top right. The privacy policy opens from Settings, General, Privacy policy. A person deletes the account from Settings, Account, "Open deletion page". That page opens in the browser, asks for a sign-in and sends a new code to the account's email address. The review account's mailbox is not shared, so this account cannot be deleted during review. The steps, and what is deleted and kept, are on https://forms.buwiz.com/delete-account, which needs no sign-in.

The app is called Buwiz Forms in the listing, under its icon and on its screens. The practice account carries no real taxpayer and files nothing.

## Short text (500 characters max)

```text
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
Independent app, not a government app. "Continue with email": review email, then six-digit code (no email is sent). Set any 4-digit PIN. Choose "Just me or my business". Create a taxpayer: TIN 000-123-453, made-up name. Skip "Verify this TIN". To practice filing, open the "Test TIN" row on Home, then its own "Forms" tab. Add a year and form 1601C, New return. Fill in what "Check" lists, then Queue. A practice message shows; nothing reaches the BIR. The BIR seal is only part of the printed form.
=======
Independent app, not a government app. "Continue with email": review email, then the code (no email is sent). Set any 4-digit PIN. Choose "Just me or my business". New taxpayer: TIN 000-123-453, made-up name. Skip "Verify this TIN". Practice filing: open the "Test TIN" row on Home, then its own "Forms" tab. Add a year and form 1601C, New return. Fill in what "Check" lists, then Queue. A practice message shows, nothing is filed. "Mail" has 3 test letters. The BIR seal is only on the printed form.
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
```
