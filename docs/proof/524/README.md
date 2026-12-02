# #524 real-app upgrade proof matrix

Base branch: `feat/accounts-and-lock`. Harness commit under test: this branch's working tree. Every fixture is a pre-rooms device folder written by the app's test-only fixture code at schema 24 (the public v0.2.0 schema); no owner's data, production relay or real BIR is touched.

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

Generated evidence: `a2-rehearsal.md` (per-table digests and the shape-14 cut lines) and `zips/` (the safety zips and recorded raw SHA-256 files). Command: `A2_REHEARSAL_OUT=docs/proof/524/a2-rehearsal.md A2_REHEARSAL_ZIPS=docs/proof/524/zips cargo test --locked -p bir-core --lib a2_rehearsal -- --ignored --nocapture` — 1 passed, 0 failed.

## Undo with the public v0.2.0 code

`a2-rehearsal-v0.2.0-restore.txt` records `scripts/a2_old_release_restore.sh v0.2.0 docs/proof/524/zips <work>`: all 13 restorable safety zips restored by the v0.2.0 tag's own `stage_database_zip` + `install`, opened with v0.2.0, and every table digest compared equal (25 tables; 23 for the v22 shape). Shape 11b has no zip because it is refused before a claim. The v0.2.0 code does not apply the newer queued-send safety rewrite, so its byte-for-byte undo remains valid; the current-build import behavior for shape 4 is proven separately in `a2-rehearsal.md`.

## Not claimed by this matrix

The generated report itself names the remaining out-of-harness proofs: the public v0.2.0 binary's own UI open, sends through the running app/mock relay (including a send cut mid-pipe), a real VM power cut, and phone-simulator paths. Those are not represented as passed here.
