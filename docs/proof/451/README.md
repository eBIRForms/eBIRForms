# Windows smoke after the accounts join

Proof for issue #451, recorded on Windows at a local-only overlay:

- base: `7b426ced962a1e1217bdad2801213e9b813720d5`
- overlay merge tested: `ef86d302f1e04c452084c83a13c11e09c39f111e`
- included approved heads: #876 `90861a4d4d3cf22530ca9c084b3a3be28eeca3c7` and #873 `58c84829f60dbf25362e77875a53ac96eb1452d8`
- the overlay merge itself was never pushed

Runs used the loopback mock account server, scratch rooms data, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, and no keychain. `BIR_AUTH_BYPASS` was not set in the runner environment and `BIR_SFTP_LIVE` was never set.

Files:

- `windows-smoke-overlay.mp4`: full annotated recording of the supplemental dry-run `--allow-send` run.
- `windows-smoke-overlay-timelapse.gif`: 9.1-second timelapse, under 8 MB, covering sign-in through the sign-out attempt.
- `recipe-tables.md`: exact and supplemental recipe result tables.
- `exact-report/` and `supplemental-report/`: runner reports and logs.
- `exact-signout/` and `supplemental-signout/`: final receipts, failure trees, and screenshots.
- `key-screens/`: setup, form, queue-send, and sign-out evidence frames.
- `queue-pass-signout-fail-side-by-side.png`: queue-send success beside the remaining sign-out failure.
