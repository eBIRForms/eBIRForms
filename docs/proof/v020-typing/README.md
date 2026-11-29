# v0.2.0 release typing check

Result: the release build stops at the Buwiz account gate. No taxpayer, draft, form, or money box is reachable without signing in, so the money-key probes were not run.

## Inputs

- App source: tag `v0.2.0`, commit `72f04f892e717785b03d943626ebc51c06828644` (detached checkout).
- NSH source: v0.2.0 pin `70d8ff26b9e9dccb17a908de97cd4a3f3e381276` (detached sibling checkout).
- NSH CLI built from that pin: `nsh 0.6.1 (70d8ff2)`.
- Windows build: `nsh package --target windows` completed, then `scripts/package_nsh_windows.ps1` completed. The produced artifacts were the Setup program, MSI, MSIX, update archive and checksum file.
- Runtime environment: `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, `BIR_SFTP_DRY_RUN=1`.
- Database: a new empty scratch database file.
- No real taxpayer data was used. Queue, Send and Submit were never opened or pressed.

## How far the app gets

The app window opens and shows only:

- `Welcome to eBIRForms`
- `Sign in with your Buwiz account to file from this computer.`
- `Sign in`
- `Create account`

The filing frame is not shown. The only offered local paths are the remote-account device flow or account creation, so the check stopped here as instructed.

![The v0.2.0 release build stopped at the Buwiz account gate](01-account-gate.png)

## Why the test variables do not open the gate

At this tag, `crates/bir-app-api/src/account_gate.rs` compiles two different `auth_bypass_enabled` functions. The release-build variant is:

```rust
#[cfg(not(debug_assertions))]
pub fn auth_bypass_enabled() -> bool {
    false
}
```

`nsh/shell/app.ts` reads `bir.cloud_account_gate().unlocked` during boot. When it is false, the shell sets `cloudLocked` and skips loading the filing UI. That is the behavior shown in the screenshot.

## Money probes

Not applicable: sign-in blocked the released build before any draft could be reached.

| Probe | Typed | Saved |
|---|---:|---:|
| Item 15 amount `99999999.99` | not run | not run |
| Item 15 amount `1000000.005` | not run | not run |
| Item 15 amount `15000.50` | not run | not run |
| Mid-amount Backspace+insert | not run | not run |
