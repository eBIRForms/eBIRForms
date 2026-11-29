# Windows machine-readiness proof for PR #690

driver: gpui-agent-cli 0.5.0

This evidence was collected on the Windows proof machine for app commit `608d51bfe19336607e4469a70df2a3c7b1f07436` (`608d51bf`) on `main`.

## Machine and pinned inputs

- OS: Microsoft Windows Server 2022 Standard, 10.0.20348, build 20348
- Free disk after proof: 44.05 GB
- NSH pinned ref: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- nsh version: `nsh 0.6.1 (8c78cfd)`
- Cargo target: `~/BuwizNsh/target-proof-main-608d51bf`
- Safety environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`

## Results

- PASS `just nsh-check`: `nsh-app-ebirforms` checked in 9m 7s; its Rust crate built in 14m 44s. Cargo reported one warning, hidden unless `-v` is used.
- PASS `just nsh-build`: the Rust crate reused the check build in 1.0s; `App.tsx` built into `.nsh/out` as 1.2 MB JS, 3.6 MB bytecode, 66 assets.
- PASS `cargo test --locked -p bir-core`: the main unit suite passed 1944 tests with 0 failed and 13 ignored; the sample-payload integration suite passed 151 tests with 0 failed and 1 ignored; the remaining test binaries and doc-tests passed or contained zero tests.
- PASS gpui-agent validation: the proof suite validated as 1 recipe, 1 recipe file, 0 problems with gpui-agent-cli 0.5.0.

Full local logs remain on the proof machine under `~/proof-logs/`. Key tail lines are preserved in this directory:

- `nsh-check.tail.txt`
- `nsh-build.tail.txt`
- `cargo-test-bir-core.tail.txt`
