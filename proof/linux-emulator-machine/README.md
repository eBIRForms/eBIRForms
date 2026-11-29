driver: gpui-agent-cli 0.5.0
recipe: agent-recipes/e2e/machine-first-run.wants
suite: agent-recipes/e2e/machine-proof.json

# linux-emulator-machine proof

This branch proves a fresh Linux build/test and Android emulator machine for hexuria/buwiz-forms.

App commit under test: `608d51bfe19336607e4469a70df2a3c7b1f07436` (`main` at clone time; this branch adds proof artifacts and the machine-first-run recipe only).

Safety: every app run is a local dry-run test build with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; Android development builds use only the repository wrapper's permitted local test environment. `BIR_SFTP_LIVE` is never set, the mock account server is loopback-only, and no credential, token, certificate, key, or `.env` value is printed or committed.

## Proof layout

- `logs/` — one log per setup/proof step; no log is overwritten by a later step.
- `media/` — screenshots and the screen recording with taps shown.
- `report.json` / `report.md` — gpui-agent recipe outputs once the Android run completes.

## Machine-first-run recipe

`agent-recipes/e2e/machine-first-run.wants` is deliberately small and platform-neutral: a fresh scratch database reaches first-run setup, gpui-agent presses **Just me**, and the New taxpayer form appears. Run it through `gpui-agent recipe run` on any supported target after the app is launched with the repository's pinned NSH agent toolchain.

## Results

| proof step | status | evidence |
| --- | --- | --- |
| gpui-agent recipe validation | PASS | `gpui-agent-cli 0.5.0`; `just e2e check machine-proof` validated 1 recipe, 1 file, 0 problems |
| `xvfb-run -a just test` | PASS | completed with exit 0; no failed test-result lines in `logs/xvfb-just-test.log` |
| Android emulator acceleration and boot | PASS | `KVM (version 12) is installed and usable.`; boot wait completed in 73 seconds without the SwiftShader fallback |

Remaining machine proof is in progress.
