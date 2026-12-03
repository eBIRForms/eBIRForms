# macOS desktop store-shots-apple validation

Validated the uncommitted five-target desktop recipe fix in `/Users/devin/repos/pr901fix` at base commit `7b900d71fce995f1732c2f1cd8e8cb3091f56a8d`.

Runs used loopback mock accounts, scratch devices/databases, invented data only, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, and no `BIR_AUTH_BYPASS` in the environment. Kit pin `88cc9f247be48ced75e5146843efcff13b8dcb67`; CLI `nsh 0.6.1 (88cc9f2)`; driver `gpui-agent-cli 0.5.0`.

- run1: 7/7 pass; `store-capture` 6,975 ms in report / 6,955 ms in receipt
- run2: 7/7 pass; `store-capture` 6,966 ms in report / 6,953 ms in receipt

Each run folder contains form-filled, totals, home, library, profile, settings, sanitized report/log/receipt copies. `macos-store-shots-two-runs.mp4` is the annotated external screen recording covering both runs because the desktop runner does not implement video recording.
