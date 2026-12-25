# Test fixtures

`server_include_all_001496efe.json` is the server repo's `tests/fixtures/tax_profiles_all.json` verbatim (`buwiz-com/buwiz-com` main at `001496efe`). Refresh it from the server repo each release.

`server_include_all_a835b574.json` is the current `include=all` row-shape fixture, copied from the server test answers in `buwiz-com/buwiz-com` through commit `a835b574447179d6bae78281a9136b2eeb65ea3a` (`tests/tax_profiles.rs`, `tests/tax_profile_details.rs`, `tests/sharing.rs`, `tests/pause.rs`, `tests/confirmations_feed.rs`, and `tests/tin_copy.rs`). Refresh it when the server's row shape changes, and update the server commit named here and in the fixture file name in the same change.

The reserved test roots `000000000` and `111111114` keep the server's real test-root shape: `test_only: true`, the dry-run test message when sendable, and no `confirmation_email` or `copy`. Rows carrying those full-scope fields use invented non-test roots instead: `123456789` is the synthetic root used by the server's TIN-mail tests, and `000222001` is the synthetic root used by its sharing tests. They are fixture values, not real taxpayer TINs; their rows are labelled `SYNTHETIC`. The result is a parser-compatibility fixture rather than a byte-for-byte server answer.
