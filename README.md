# Proof media for pull request 1053 — iPhone

Counted app commit: `8d64f6a3b65634decd93640dfe6d43d113241bd6`.

Environment: one iPhone 17 Pro simulator (`iPhone 17 Pro eBIR proof`, iOS 26.5), loopback mock accounts, scratch databases and data, `--allow-send` with the dry-run send path, `BIR_SFTP_DRY_RUN=1`, and checkout-only `CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-proof1053`. No recipe or app file was overlaid or edited.

All three suites pass sign-in, setup and taxpayer sign-up, then fail at `switch-test-tin` step `s1` (`click context-pill`) because the shared desktop recipe uses `context-pill`; the narrow phone shell does not expose that id and the suite wires no phone variant for this entry. The remaining required entries did not run.

SHA-256:

- iPhone simulator host executable used for `1044-server-ending-save` (`ios-20261212-143740`): `b0740402b4e5189804ab4582b5f157c2c28b87f3303dce0a0150634603998323`
- iPhone simulator host executable used for `527-server-ended-gate` (`ios-20261212-145924`): `aec12dd6b030b3b66ab3ce9687832c95699338d7a257503e4389236059d4027e`
- iPhone simulator host executable used for `527-server-ended-positive` (`ios-20261212-150150`): `7b6fbe109937f96109d80276aa96fd0cbf482c0b09c6f3d5d3b7025ddf2ac62e`
- `mock_account`: `13fa3bce5e49f9ad7eaec0c5e80f60b3ee6e53a302b10260a897feb59702fcd9`

The iOS launcher relinked the simulator host before each launch and the measured hash changed, so the hashes above are listed per run.

Files, concatenated from the runner's per-recipe `--record` videos:

- `proof-media/ios-1044-server-ending-save.mp4` — run `ios-20261212-143740`, FAIL: 3 pass, 1 fail, 12 not run, 45.5 s.
- `proof-media/ios-527-server-ended-gate.mp4` — run `ios-20261212-145924`, FAIL: 3 pass, 1 fail, 11 not run, 35.5 s.
- `proof-media/ios-527-server-ended-positive.mp4` — run `ios-20261212-150150`, FAIL: 3 pass, 1 fail, 7 not run, 35.7 s.
