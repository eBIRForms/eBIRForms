# PR #681 Android system-Back proof

Date: 2026-11-29. Machine: Linux + KVM Android emulator (`emulator-5554`, Pixel 7 API 35).

## Builds

- AFTER: local merge `a760f0fe32c79d13fc518e5d97c0c9f78f021591` (`origin/main` `608d51bfe19336607e4469a70df2a3c7b1f07436` merged into `fix/383-auth-back` at the verified recorded head `69686be61e14d5ecb68296a71923293c223dbf5a`). Android target folder: `target-nsh-pr383-merged` (job-local, deleted after use).
- BEFORE: current main `608d51bfe19336607e4469a70df2a3c7b1f07436` in a detached worktree. Android target folder: `target-nsh-pr383-main` (job-local, deleted after use).

Both runs were development Android hosts with `EBIR_TEST_ENV=1`, `BUWIZ_NO_KEYCHAIN=1`, `BIR_SFTP_DRY_RUN=1`, scratch databases, and no `BIR_AUTH_BYPASS`. `BUWIZ_ACCOUNT_URL` and `BUWIZ_SERVER_URL` were `http://127.0.0.1:3008` only. `BIR_SFTP_LIVE` was never set.

## Driver and recipe

Driver: `gpui-agent-cli` 0.5.0 semantic actions over the NSH window plane, with adb only for screenshots and screen recordings. The semantic recipe map is `back-proof.recipe.json`; the executable capture orchestration is in:

- `signin-back-cases.sh` — sign-in first/email/code-page navigation and Back captures;
- `setup-back-cases.sh` — first-run setup Back captures;
- `capture-back.sh` — one semantic `system back`, before/after screenshots, and one screen recording.

The OTP/PIN controls expose their testID on a generic parent. The driver found the child semantic textbox and sent digit keys to that node; no fixed coordinates or OS keystroke injection were used. `show_touches` was enabled for recordings. Where the software keyboard would otherwise consume the first hardware Back, the driver first used the agent's semantic `system keyboard-hide`; this does not change the page being tested.

## Loopback account proof

The mock account server listened only on `127.0.0.1:3008`. `logs/mock-account.log` records the sign-in traffic used here, including `POST /auth/email/start`, `POST /auth/email/resend`, `POST /auth/email/verify`, and `GET /me`; every sign-in request used for this proof landed in that loopback mock log. No evidence of `account.buwiz.com` appears in the proof logs.

## Results

Issue #383's meaning of “first page” is the sign-in start page (`gate-start`, the page with **Continue with email**). The email entry page is the next page. captures named `a0-first-page-back` cover the true first page; captures named `a-email-page-back` cover the email entry page.

| Case | BEFORE main `608d51bf` | AFTER merge `a760f0fe` |
|---|---|---|
| Sign-in first page Back | `left-app` | `left-app` |
| Sign-in email entry Back | `gate-start` | `gate-start` |
| Sign-in code page Back | `gate-email-page` | `gate-email-page` |
| Setup PIN page Back | `left-app` | `setup-card` |
| Recovery-key page Back | `left-app` | `setup-pin-card` |
| Corrected PIN continues to same recovery key | not applicable: BEFORE left the app | yes |
| Setup choice page Back | `left-app` | `left-app` |

Machine-readable result files: `results-main.tsv` and `results-merged.tsv`.

## Capture files

Each case has a before screenshot, an after screenshot, and a screen recording:

```text
shots/<main|merged>-<case>-before.png
shots/<main|merged>-<case>-after.png
video/<main|merged>-<case>.mp4
```

Case names:

```text
a0-first-page-back
a-email-page-back
b-code-page-back
c-pin-page-back
d-recovery-key-back
e-choice-page-back
```

The BEFORE/AFTER contrast required by the pull request is the setup behavior: on main the PIN and recovery-key pages leave the app; at the merged head they go one step back. The sign-in code-page behavior was already present on main and remains correct at the merged head.
