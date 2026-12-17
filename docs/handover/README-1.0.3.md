# 1.0.3 handover (conductor, 2026-12-17 00:37 UTC)

The owner moved all app work to the cloud machines. Store submission work (App Store, Google Play, Microsoft Store) is paused: the cloud machines have no access to the owner's accounts.

## Team
- Workers: spin-win-2, spin-win-4.
- Verifiers: spin-win-1 checks spin-win-2; spin-win-3 checks spin-win-4.
- A worker merges into html-removal/union-next (merge commit) only after its verifier says PASS.

## Where things are
- html-removal/union-next: the combined 1.0.3 branch (1.0.2 merged in; native print for Windows, Linux, Android, iOS; P5 deletions; Linux without WebKitGTK; print-fidelity kinds 1-2 being merged).
- html-removal/macos-print-fixes 8d5db42c: macOS print fixes. Verified on a Mac: print-apple 6/6, print-apple-native 21/21, print-mac-guards 7/8 (the 8th recipe fixed in 8d5db42c, not yet re-run on a Mac).
- html-removal/macos-print-gate: macOS native print gate; green on GitHub 124/124 (run 49914156242); review fixes pending (probe bound, None fails closed, placement fields required).
- html-removal/version-1.0.3 e4725c85: version bump + release notes. Do not merge until union-next is green.
- html-removal/print-fidelity: native print consistency fixes (kinds 1-2 done). Unfinished kind 3 on html-removal/print-fidelity-k3-wip with docs/handover/print-fidelity-native-check.md.
- docs/handover/android-print-e2e.md (branch html-removal/handover-android) and docs/handover/macos-ios-print-e2e.md (branch html-removal/handover-apple): notes from the Mac sessions.

## Rules that still apply
- Print checks are native-only (owner 2026-12-16): never compare against the old HTML print.
- Values print in Arimo on all 44 forms (owner 2026-12-17).
- The HTML oracle code is retired only after 1.0.3 (two PRs).
- Every commit: hexuria <295542929+hexuria@users.noreply.github.com>. Never rewrite pushed commits. Never touch ~/BuwizNsh or ~/.cargo.
- App runs use BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 (mock-accounts suites set BIR_AUTH_BYPASS=0 themselves). Nothing to the production relay or the real BIR.

## Open GitHub issues on union-next
- "NSH app (Windows, build)" runs out of disk on the runner (fix on html-removal/ci-win-disk).
