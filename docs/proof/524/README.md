# #524 real-app upgrade proof matrix

Base branch: `feat/accounts-and-lock`. Harness commit under test: this branch's working tree. Every generated fixture is a pre-rooms device folder written by the app's test-only fixture code at schema 24 (the public v0.2.0 schema), except case 15 below, whose database was produced by the released v0.2.0 macOS app itself. No owner's data, production relay or real BIR is touched.

## Matrix run here

| Case | Install shape | Proof | Result |
|---|---|---|---|
| 1 | Solo owner PIN, four forms, filed return + receipt, eBIRForms BLOB, year facts, overrides, dark theme | per-table digests before/after, safety undo | PASS |
| 2 | Help desk admin PIN, authenticator, recovery key, six clients | per-table digests before/after, safety undo | PASS |
| 3 | No saved sign-in; A answers Not mine, B opens with admin PIN | correct room, untouched-then-moved data, digests, undo | PASS |
| 4 | Three Queued returns and one Submitted awaiting email; one queued row has `submission_put_started_at` | moved bytes table-equal; restore holds only unstarted sends as Draft, started send stays exactly stored | PASS |
| 6 | Practice account first, then real account opens old lock | practice never claims; real account claim digests/undo | PASS |
| 7 | v22-shaped plain file with v23/v24 tables dropped | migration/open path, digests/undo | PASS |
| 8 | Solo authenticator, no PIN | correct authenticator unlock, digests/undo | PASS |
| 9a | Taxpayer with no `access_mode` | open without old lock, digests/undo | PASS |
| 9b | Solo with no `admin_tin_root` | open without old lock, digests/undo | PASS |
| 10 | Archive-restored foreign help-desk file plus two safety files | safety files move with the room, digests/undo | PASS |
| 11a | Unversioned painted-era file (`user_version=0`) | migration/open path, digests/undo | PASS |
| 11b | Encrypted painted-era/non-plain file | permanent refusal, file byte-for-byte, no room | PASS |
| 12 | Crash `-wal` with real commits | WAL recovery, digests/undo | PASS |
| 13 | Debug `bir_data.dev.db` beside real file | dev file not claimed or changed; real file moved | PASS |
| 14 | Power loss after each durable step of shape 1 | in-process cut/resume at 12 fsync boundaries, same end state | PASS |
| 15 | Database produced by the released v0.2.0 macOS app: one dummy taxpayer, 2026/0619E form choice, one edited Draft, old PIN set | per-table row counts and digests before/after the move, safety undo | PASS |

Generated evidence: `a2-rehearsal.md` (per-table digests and the shape-14 cut lines) and `zips/` (the safety zips and recorded raw SHA-256 files). Command: `A2_REHEARSAL_OUT=docs/proof/524/a2-rehearsal.md A2_REHEARSAL_ZIPS=docs/proof/524/zips cargo test --locked -p bir-core --lib a2_rehearsal -- --ignored --nocapture` — 1 passed, 0 failed.


## Released-v0.2.0-produced fixture

`v0.2.0-release-produced.db` is the scratch database produced on this Mac by the public `eBIRForms-0.2.0-macos-aarch64.tar.gz` artifact (SHA-256 `b5fad7b77d08af9558f6f6c6528e167aacbcea5467be0715f4cbb2b0e35933b8`, matching the published checksum). The release app was run only with `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1`, a scratch `BIR_DATABASE_PATH`, and loopback mock account server; no production sign-in, production relay, real BIR, real taxpayer data, password, code or token was used. Through the release app's own UI it created the dummy taxpayer `123456788` / “Owner Trading”, chose 0619E for 2026, opened December 2026, changed “Any Taxes Withheld?” to Yes, saved the Draft, then entered the invented old PIN `2468` in Settings › Account › Security › My PIN, pressed Set PIN, and quit. The database itself stores only the PIN hash, never the digits. Fixture SHA-256: `2300e8626ff7128bc9e7cb9879e80a34618bad799395d89b0b8a5b2bf382ec58`. The generator is `scripts/make_v020_locked_fixture.sh`; it downloads and checksum-verifies the public artifact, launches it only against the loopback mock/scratch database, validates the locked fixture shape, and copies the invented-data database.

The current-build proof is shape 15 in `a2-rehearsal.md`: the claim is unlocked through `LegacyCredential::Pin("2468")` and every table's row count and digest is unchanged across the move. The driven visible recipe is `agent-recipes/e2e/legacy-v020-lock.json`: the runner plants this fixture, signs in only to the loopback mock account server, waits for `legacy-unlock-pin`, types the runner-owned invented PIN fixture into the masked old-PIN cells, and waits for the room frame/drafts tile. On this checkout's pinned kit the last typing step is expected to hit secure-field focus bug #872 until the 0.6.1 backport lands; the recipe is committed so it is the proof run once that driver fix is present.

## Undo with the public v0.2.0 code

`a2-rehearsal-v0.2.0-restore.txt` records `scripts/a2_old_release_restore.sh v0.2.0 docs/proof/524/zips <work>`: all 13 restorable safety zips restored by the v0.2.0 tag's own `stage_database_zip` + `install`, opened with v0.2.0, and every table digest compared equal (25 tables; 23 for the v22 shape). Shape 11b has no zip because it is refused before a claim. The v0.2.0 code does not apply the newer queued-send safety rewrite, so its byte-for-byte undo remains valid; the current-build import behavior for shape 4 is proven separately in `a2-rehearsal.md`.

## Not claimed by this matrix

The generated report itself names the remaining out-of-harness proofs: sends through the running app/mock relay (including a send cut mid-pipe), a real VM power cut, and phone-simulator paths. Those are not represented as passed here.
