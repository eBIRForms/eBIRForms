# PR 1029 proof media

macOS mock-account runs on main `30e95c1a` plus the recipe-only diff:

- `lock-forgot-mock`: 2/2 pass; receipt recipe `lock-forgot-macos`, 2,053 ms.
- `lock-no-biometric`: 2/2 pass; receipt recipe `lock-no-biometric-macos`, 1,852 ms.

No application code changed. The images show the owner-lock page, the Forgot PIN fallback, the PIN-only lock without a biometric control, and the unlocked frame after the owner PIN.
