# Windows Hello absent on Windows

Proof of the no-hardware fallback for #536 on Windows Server 2022. The run used the local-only #873 overlay only because first sign-in on main was still blocked before the target flow; the proof overlay was never pushed. The product diff is only the runner allowance and recipes.

Command: `just e2e windows windows-hello-no-hardware --accounts mock` with `EBIR_TEST_OS_LOGIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`, and no `BIR_AUTH_BYPASS`.

Result: all four recipes passed. The lock page showed the owner PIN, no Windows Hello button and no biometric offer; the runner's invented owner PIN unlocked back to `nav-home`; Settings > Account > Security existed with the PIN row and no Windows Hello row or switch. No Windows credential was typed and Win+L was not used.

The PNGs here are the lock page, the post-unlock home, and Settings > Account. The receipt is `windows-hello-no-hardware-receipt.json`.
