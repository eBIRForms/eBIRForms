# #531 phone background-lock proof

Mock-account mode only; invented account and PIN.

- `iphone-lock-after-background.png`: after the iPhone app goes to the background it returns locked.
- `iphone-switcher-logo-cover.png`: the iPhone app switcher shows only the logo cover, not filing data.

The macOS screen-lock implementation is covered by `nsh/src/desktop.rs` test `a_screen_lock_or_unlock_notice_counts_as_a_lock_event` and `nsh/shell/lockEvents.test.ts` test `the first screen-lock count is only the baseline; a later change locks`.
- `macos-screen-lock-injection-cloud-gate.png`: posting a synthetic distributed `com.apple.screenIsLocked` notice changed the unlocked Home surface to a locked surface, proving the notice is heard, but the visible end state is again the cloud sign-in gate rather than the owner lock page.

## Merged-head runtime check (b6d73142, 2026-12-02)

`merged-head-screenlock-pass.png` is the owner PIN lock page after posting only a synthetic distributed `com.apple.screenIsLocked` notification to an unlocked Home window; no real screen lock, system password or production service was used. `gate-start` was absent in the agent snapshot. Because the pure empty-device sign-in still blanks before Home, the unlocked starting state used the disclosed scratch `access_mode=helpdesk` workaround. Receipt: `merged-head-screenlock-pass-receipt.json`.

## Fixed runtime pass (2026-12-02)

`fixed-screenlock-pass.png` is the owner PIN lock page after posting only a synthetic distributed `com.apple.screenIsLocked` notification to the unlocked Home reached by the pure empty-device first sign-in. `gate-start` was absent in the agent snapshot. No real screen lock, system password or production service was used. Receipt: `fixed-screenlock-pass-receipt.json`.
