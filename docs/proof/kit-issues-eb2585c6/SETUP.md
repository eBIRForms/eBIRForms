# Kit device-proof setup facts

- app commit: eb2585c61ebe0656c53d4c77a1219ff682e94484 (origin/main at fetch time 2026-12-01)
- worktree: $HOME/repos/buwiz-forms-kitproof (detached, no repo files altered)
- NSH pin: c47f05efb2aa2f3f8e6028400a51a060d24e16a6 (sibling $HOME/repos/nsh verified detached at exactly this)
- nsh CLI: ~/BuwizNsh/tools/bin/nsh -> "nsh 0.6.1 (c47f05e)"
- cargo 1.99.0 (5f94df478 2026-08-27), rustup toolchain 1.99.0-aarch64-apple-darwin
- gpui-agent CLI: $HOME/.cargo/bin/gpui-agent, gpui-agent-cli 0.5.0
- machine: macOS arm64, 12 cores, 16 GB, Xcode 27, iOS 27.0 simulator runtime
- build target dirs: $HOME/BuwizNsh/target-kitproof (macos), $HOME/BuwizNsh/target-kitproof-ios (ios)
- scratch databases only under ~/BuwizNsh/agents/kitproof-*.db
- safety env on every app run: BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 (BIR_SFTP_LIVE never set)
- invented local throwaway gpui-agent token, never printed in evidence
- taxpayer profile: invented demo values only (machine-agent-proof params tin 11111111400000, name E2E MACHINE PROOF, rdo 040, zip 1000); TIN under test 000123453 per issue steps
- gpui-agent 0.5.0 has no key_delay option: pacing is done by sending individual keys/chords with measured sleeps; documented per attempt
