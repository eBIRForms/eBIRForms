# Manual gpui-agent proof: Forgot PIN by email on Linux

Merge head a8cef7779c1d45783c9813a6c2af42d624552915 (df7f5c38 + #1072 + #909 + #1120), repo /home/ubuntu/repos/batch6-preproof.
Driven BY HAND through gpui-agent (no recipes): driver /tmp/proof1120-manual/drive.py reusing the runner's launch/mock
infrastructure; mock accounts, no auth bypass (BIR_AUTH_BYPASS removed), EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1.
Accounts: alpha@example.com (A), bravo@example.com (B) on the loopback mock; deterministic mock codes read from the mock's own log.
The legacy fixture was planted; sign-in set the device owner PIN 1357 (the fixture's documented invented PIN).

## 1. Happy path — PASS
- Locked from the avatar menu, "Forgot PIN?" mailed the code (mock log: PIN reset code for alpha@example.com).
- Typing the mailed code opened the Set PIN page; new PIN twice + Done reached Home (frame).
- Old PIN refused: typing the pre-reset PIN 1357 shows red cells and "Wrong PIN." (shots/06).
- New PIN opens: typing the reset PIN unlocks to Home (shots/07).

## 2. Wrong code five times — PASS, exact sentences
1. "That reset code is not right."
2. "That reset code is not right."
3. "That reset code is not right."
4. "That reset code is not right."
5. "Too many wrong codes. Ask for a new reset code." (shots/08-wrong-code-attempt-5.png)

## 3. Code of account A typed as account B — PASS
- A signed out from the lock page ("Not you? Sign out"); B signed in fresh and set the PIN.
- On B's lock page the account reads br•••@example.com; B's reset page: "We sent a 6-digit reset code to br•••@example.com".
- The live unspent code the mock had mailed for alpha@example.com (A) was typed into B's code page.
- Sentence: "That reset code is not right." — red cells, no Set PIN. B's own mailed code was a different number
  (mock log: alpha 246813 vs bravo 246815). (shots/11-cross-account-code.png)

## 4. Quit on the code page and reopen — PASS
- Quit through the app's own Quit action (ctrl-q, menu.eBIRForms/Quit eBIRForms) while the reset code page was open
  (shots/12-code-page-before-quit.png); relaunched the same scratch device and database.
- What the person sees after reopening (shots/13-after-reopen.png): the plain owner lock page (Unlock eBIRForms,
  br•••@example.com, empty PIN cells, "Forgot PIN?" and "Not you? Sign out"). The reset panel is NOT restored:
  no code cells, no "We sent a 6-digit reset code" line. No Home, no sign-in gate. The person who still cannot
  remember the PIN taps "Forgot PIN?" again, which mails a fresh code.

## Evidence
- shots: /tmp/proof1120-manual/shots/01..13 (+10b)
- run log, mock-account log, app logs: /tmp/proof1120-manual/evidence/
- machine results: /tmp/proof1120-manual/results.json
