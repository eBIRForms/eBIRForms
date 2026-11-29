# v0.2.0 release typing check

Two Windows runs of the same release package are recorded here:

1. without the account mock: the release build stops at the real account gate;
2. with the sanctioned loopback mock: sign-in succeeds, a 2551Q draft is reachable, and three of four real-key money probes save the wrong amount.

## Inputs

- App source: tag `v0.2.0`, commit `72f04f892e717785b03d943626ebc51c06828644` (detached checkout when built).
- NSH source: v0.2.0 pin `70d8ff26b9e9dccb17a908de97cd4a3f3e381276` (detached sibling checkout).
- NSH CLI built from that pin: `nsh 0.6.1 (70d8ff2)`.
- Windows build: `nsh package --target windows` completed, then `scripts/package_nsh_windows.ps1` completed. The produced artifacts were the Setup program, MSI, MSIX, update archive and checksum file.
- Database: new empty scratch database files.
- No real taxpayer data was used. Queue, Send and Submit were never opened or pressed.

## Run 1: no account mock

Runtime environment: `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, `BIR_SFTP_DRY_RUN=1`.

The app window opened and showed only:

- `Welcome to eBIRForms`
- `Sign in with your Buwiz account to file from this computer.`
- `Sign in`
- `Create account`

The filing frame was not shown. The only offered local paths were the remote-account device flow or account creation, so that run stopped there as instructed.

![The v0.2.0 release build stopped at the Buwiz account gate](01-account-gate.png)

At this tag, `crates/bir-app-api/src/account_gate.rs` compiles the release variant of `auth_bypass_enabled` as `false` under `cfg(not(debug_assertions))`. `nsh/shell/app.ts` reads `bir.cloud_account_gate().unlocked`; when false, the shell sets `cloudLocked` and skips loading the filing UI.

## Run 2: loopback mock account

The mock was run with `just mock-account` at `http://127.0.0.1:3008`. The app environment kept `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, dropped `BIR_AUTH_BYPASS`, and pointed both `BUWIZ_ACCOUNT_URL` and `BUWIZ_SERVER_URL` at the loopback mock.

Sign-in succeeded through the browser device approval as `dev@buwiz.local`; auto-approve and production credentials were not used. Two setup friction points were observed:

- after Sign in, the app said to finish in the browser, but no browser window/tab visibly opened or came forward; the exact loopback URL was entered manually in the already-open browser;
- `BIR_SHELL_START=setup=solo` was set, but the first-run solo choice still had to be pressed manually.

Only the demo taxpayer was created through the UI: Juana Santos, TIN root `000123453`, Individual, RDO `039`, ZIP `1100`, with the `Non-VAT professional` setup. An editable BIR Form 2551Q draft for Q4 2026 was opened.

Video: [mock-v020-typing.mp4](mock-v020-typing.mp4) (about 64 seconds).

![Mock browser approval](mock-02-browser-approval.png)

![Editable 2551Q Q4 2026](mock-06-form-2551q-q4-2026.png)

## Real-key item 15 results

The field was driven by real mouse focus and keyboard keys. `set_text` was never used. After each probe the draft was read back read-only from SQLite. The persisted semantic field was `creditable_tax_withheld`; the literal key `frm2551Qv2018:txt15` was not present recursively in `data_json`.

| Probe | Typed/key sequence | Display after save | Saved raw value | Result |
|---|---|---:|---:|---|
| 1 | Ctrl+A, type `99999999.99`, Enter | `10,000,000.00` | `9999999.999` | wrong: one decimal digit lower; validation says at most two decimal places |
| 2 | Ctrl+A, type `1000000.005`, Enter | `100,000.01` | `100000.005` | wrong: one decimal digit lower; validation says at most two decimal places |
| 3 | Ctrl+A, type `15000.50`, Enter | `1,500.50` | `1500.5` | wrong: one decimal digit lower |
| 4 | Ctrl+A, type `1234567890`, Left, Left, Backspace, type `8`, Enter | `1,234,567,890.00` | `1234567890.0` | correct for the intended final digit string |

![Probe 1 typed 99999999.99 but displayed 10,000,000.00](mock-07-probe1-99999999.99.png)

![Probe 2 typed 1000000.005 but displayed 100,000.01](mock-08-probe2-1000000.005.png)

![Probe 3 typed 15000.50 but displayed 1,500.50](mock-09-probe3-15000.50.png)

![Probe 4 mid-amount Backspace and insert](mock-10-probe4-backspace-insert.png)

## Files

- `mock-report.json`: sanitized machine-readable run report.
- `mock-final-draft-2551q.json`: final draft JSON read back from the scratch database.
- `mock-01-account-gate.png` through `mock-10-probe4-backspace-insert.png`: screenshots of the mock run.
- `mock-v020-typing.mp4`: short recording of the mock run and probes.
- `01-account-gate.png`: screenshot of the no-mock run's account gate.
