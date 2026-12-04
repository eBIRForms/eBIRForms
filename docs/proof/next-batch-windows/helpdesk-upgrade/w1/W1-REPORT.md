# W1 locked help-desk upgrade proof

Checkout: `C:\Users\Administrator\repos\eBIRForms-nextbatch`, HEAD `6c7d701217a547adad0b3c9b8d40ee277c3d456f` (short `6c7d7012`), clean before the proof. Real visible Windows app, mock accounts, no `BIR_AUTH_BYPASS`, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, target `C:\helpdesk-upgrade-target`.

## Answers

1. First upgraded run: entering legacy help-desk PIN `1357` reached Home. Sidebar line: `Help desk admin` / `TIN 000-000-000`. Settings opened (Account settings visible).
2. Quit/relaunch same device: owner PIN page accepted `1357` and the next page was the help-desk Sign in page.
3. Admin TIN `000000000` + PIN `1357`: exact visible sentence `Wrong TIN or PIN. Try again.` No Home/Settings.
4. Recovery-key path:
   - Empty submit: `Type the recovery key you wrote down when the admin PIN was set.`
   - Bogus `AAAA-BBBB-CCCC-DDDD`: `That recovery key does not match. Check it and try again.`
   - No Home/Settings.
5. Computer-login control: actual Windows UI label remained `Use my Mac login instead`. Clicking it produced `Mac login was cancelled or did not match.` No Home/Settings. (`EBIR_TEST_ENV=1` deliberately does not show a real OS prompt.)
6. Client `123456788`, Forgot PIN/admin override with admin PIN `1357`: exact visible sentence `Wrong admin PIN or code. Try again.` No admin/client override access.
7. Client `123456788` + its own PIN `2222`: this did sign in and reached client Home. Sidebar line: `Legacy Fixture Taxpayer` / `TIN 123-456-788`. Settings opened (client-scoped General settings visible).
8. Therefore: the upgraded help-desk admin is locked out after the first restart, but client TIN `123456788` with PIN `2222` is a working route to that client's scoped Home and Settings. No tested route restored help-desk admin Home/Settings.

Untested: the `Use an authenticator code` alternate input mode (the fixture has no seeded authenticator secret); taxpayer `111111114` (fixture has no PIN).

Harness note: the runner's final same-device proof cannot query `app.info` while the app is at the post-owner-PIN Sign in page, so the suite report marks the final recipe failed even though the recipe steps themselves reached and screenshot-proved Sign in. Direct gpui-agent probes were then used for the sign-in controls.
