# Fixed-tree Windows W3 upgrade proof

Exact source commit `1cdb1b5578bb4d9b042afc9171da23447aa6a2c3` (`origin/rehearse/1079-on-batch10`), tree `4f50d76b36804d145429a471bfaea0c6ea2b0d9d`, clean checkout. Input database: real released v0.2.0 Windows UI-created “Just me” database, SHA-256 `c8bfedf276a664a4dd56b8a35f5f8106a54ff60a8ecee121e75da88df1a7d3f4`, taxpayer `222222225` / `Solo Owner Test`, invented scratch data only.

Environment: visible Windows app, loopback mock accounts, no `BIR_AUTH_BYPASS`, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` never set. All PIN entry used literal recipe text `2468`; no `$pin`, `$owner_pin`, or runner variable.

## Result: 3/3 fresh-copy rounds passed

Each round started from a fresh copy of the input database and proved:

1. mock sign-in, older-data page, literal `2468` → Home;
2. first quit/relaunch → owner PIN page first, `sign-in` absent before typing;
3. literal `2468` → owner Home immediately, `Solo Owner Test` / `222222225` present;
4. a real UI save worked: taxpayer profile **Address and contact → Phone** set to `09170000009`, Save, visible `Changes saved`;
5. second quit/relaunch → owner PIN page first, `sign-in` absent, literal `2468` → same owner Home/taxpayer.

No Sign in page appeared in any round. No correct owner-PIN rejection occurred.

## Input-file caveat

The release app had been quit through File → Quit before preservation. The preserved input directory now has `input-ui-made-w3.db-shm` and `input-ui-made-w3.db-wal` beside the main database in each round; the WAL file is zero bytes. The decisive successful runs copied the main database bytes into the runner scratch database before migration. Because the WAL is empty and the main database itself contains the correct PIN hash, no database content was omitted, but the copy was not the strict letter of “copy sidecars if they exist.”

## Harness explanation of the earlier false failure

The earlier “correct PIN rejected” result was harness-caused: the runner's mock-account fixture `owner_pin=1357` is merged after suite params, so `$owner_pin` in the recipe typed `1357` even when the suite set `owner_pin` to `2468`. Literal digits in the recipe avoid that override.

## Artifacts

- `common/` — suite and literal-digit recipes used by the rounds.
- `round1/`, `round2/`, `round3/` — input database copies and sidecars, hash files, runner reports/logs/receipts, direct literal-PIN receipts, semantic node text, and screenshots.
- In each round, `owner-first-shots/003-no-signin-before-owner.png` is the owner-PIN-first/no-Sign-in proof and `owner-first-shots/005-home-frame.png` is the owner Home proof.
- In each round, the save proof is under `runner/03-stage2-first-relaunch-save-window/relaunch-part-2-shots/`.

No screen recording was made for this fixed-tree follow-up; the evidence is the receipts, semantic snapshots/node text, screenshots, runner reports, and preserved input files.
