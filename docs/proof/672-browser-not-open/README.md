# Issue 672 browser-not-open proof

Real-window NSH screenshot of the Gmail sign-in failure state: the plain sentence, Try again, and Cancel, with no consent link, address, state, or PKCE code visible.

- Recipe: `just nsh-shots browser672`
- Source test: `nsh/shots/browser672.test.tsx`
- App-run guards: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`, scratch database, demo taxpayer only
- Screenshot: `672-browser-not-open.png`
