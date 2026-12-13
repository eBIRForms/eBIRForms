# Proof media for pull request 1053 — iPhone

Counted app commit: `f858aaa26dc931d34edd115153fa0effd4d1ba22`.

Environment: one iPhone 17 Pro simulator (`iPhone 17 Pro eBIR proof`, iOS 26.5), loopback mock accounts, scratch databases and data, `--allow-send` with the dry-run send path, `BIR_SFTP_DRY_RUN=1`, and checkout-only `CARGO_TARGET_DIR=/Users/devin/jobs/1053/target`. No file was overlaid or edited during the counted runs.

All three suites pass. The phone variant of `switch-test-tin` selects the synced test TIN through the narrow shell's Search tax-profile picker, and the phone tax-year variant continues on that already selected taxpayer.

SHA-256:

- iPhone simulator host executable used for `1044-server-ending-save` (`ios-20261212-170052`): `19c963561c85b95285f19355e77299955011a130bffd8a6153720ed3aa5a82ec`
- iPhone simulator host executable used for `527-server-ended-gate` (`ios-20261212-171116`): `c115ce33d7fa6e3427f34af5ed381c261a525d736d9fe0bdc3d36f6f9c04e81e`
- iPhone simulator host executable used for `527-server-ended-positive` (`ios-20261212-171437`): `0f1540a381af13281e9d48832dcbee47f15d905f8cfd475d56af2a5ff44109f8`
- `mock_account`: `6326b0331ed95cee33d2a1dab3a214936faa68e4466e6d5b695a556ef7ca6ebf`

The iOS launcher relinked the simulator host before each launch and the measured hash changed, so the hashes above are listed per run.

Files, concatenated from the runner's per-recipe `--record` videos:

- `proof-media/ios-1044-server-ending-save-f858aaa2.mp4` — run `ios-20261212-170052`, PASS: 16/16, 107.7 s.
- `proof-media/ios-527-server-ended-gate-f858aaa2.mp4` — run `ios-20261212-171116`, PASS: 15/15, 91.3 s.
- `proof-media/ios-527-server-ended-positive-f858aaa2.mp4` — run `ios-20261212-171437`, PASS: 11/11, 84.7 s.

## Earlier recipe-gap round

The first round at `8d64f6a3b65634decd93640dfe6d43d113241bd6` is retained for comparison. Those suites passed sign-in, setup and taxpayer sign-up, then failed at the shared desktop `switch-test-tin.wants` clicking `context-pill`; the narrow phone shell does not expose that id and the suites then wired no phone variant. Its `mock_account` SHA-256 was `13fa3bce5e49f9ad7eaec0c5e80f60b3ee6e53a302b10260a897feb59702fcd9`, and its per-run simulator host SHA-256 values were `b0740402b4e5189804ab4582b5f157c2c28b87f3303dce0a0150634603998323`, `aec12dd6b030b3b66ab3ce9687832c95699338d7a257503e4389236059d4027e` and `7b6fbe109937f96109d80276aa96fd0cbf482c0b09c6f3d5d3b7025ddf2ac62e`.

- `proof-media/ios-1044-server-ending-save.mp4` — run `ios-20261212-143740`, FAIL: 3 pass, 1 fail, 12 not run, 45.5 s.
- `proof-media/ios-527-server-ended-gate.mp4` — run `ios-20261212-145924`, FAIL: 3 pass, 1 fail, 11 not run, 35.5 s.
- `proof-media/ios-527-server-ended-positive.mp4` — run `ios-20261212-150150`, FAIL: 3 pass, 1 fail, 7 not run, 35.7 s.
