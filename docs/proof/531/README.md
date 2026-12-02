# #531 phone background-lock proof

Mock-account mode only; invented account and PIN.

- `iphone-lock-after-background.png`: after the iPhone app goes to the background it returns locked.
- `iphone-switcher-logo-cover.png`: the iPhone app switcher shows only the logo cover, not filing data.

The macOS screen-lock implementation is covered by `nsh/src/desktop.rs` test `a_screen_lock_or_unlock_notice_counts_as_a_lock_event` and `nsh/shell/lockEvents.test.ts` test `the first screen-lock count is only the baseline; a later change locks`.
- `macos-screen-lock-injection-cloud-gate.png`: posting a synthetic distributed `com.apple.screenIsLocked` notice changed the unlocked Home surface to a locked surface, proving the notice is heard, but the visible end state is again the cloud sign-in gate rather than the owner lock page.
