# Proof media for pull request 1254 — iPhone

Counted app commit: `854f533d32bad22a74848468211fda3cb29b197b`.

Environment: one iPhone 17 Pro simulator on iOS 26.5, loopback mock accounts, scratch databases and data, `BIR_SFTP_DRY_RUN=1`, `CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-feat1157-proof`.

Local recipe disclosure: `agent-recipes/e2e/sign-up-phone.json` was swapped uncommitted to the #1262 version from `bd2e5a3652814b18a723f394710f144e4fe0141b`. That file only drives the phone sign-up recipe; the app under test remained #1254 at the counted commit.

SHA-256:

- iPhone simulator host executable `nsh-app-nsh-app-ebirforms-d97e3e8f-ios-host`: `6ca083556fe92fa6c1e4da3290538e999493bb99903ddcc399a06ee4fff7888b`
- `mock_account`: `3934b1d3584ec2a31d41d4603f0e8f87de639940210baa5f1edf1f038ad2efa5`

Files, concatenated from the runner's per-recipe `--record` videos:

- `proof-media/ios-a4-ask-to-file.mp4` — run `ios-20261212-132620`, PASS 26/26, 116.1 s.
- `proof-media/ios-a4-owner-requests.mp4` — run `ios-20261212-132309`, PASS 5/5, 25.3 s.
- `proof-media/ios-a4-two-accounts.mp4` — run `ios-20261212-133009`, PASS 26/26, 160.6 s.
