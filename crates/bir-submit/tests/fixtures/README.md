# Test fixtures

`server_include_all_001496efe.json` is the server repo's `tests/fixtures/tax_profiles_all.json` verbatim (`buwiz-com/buwiz-com` main at `001496efe`). Refresh it from the server repo each release.

`server_include_all_1f90e127.json` is the current `include=all` row-shape fixture, copied from the server test answers in `buwiz-com/buwiz-com` commit `1f90e1278b4cb8b515d8df39a5f2328cc698b29d` (`tests/tax_profiles.rs`, `tests/sharing.rs`, `tests/pause.rs`, `tests/confirmations_feed.rs`, and `tests/tin_copy.rs`). Its TINs were replaced with the reserved test roots `000000000` and `111111114` after copying, so it is a parser-compatibility fixture rather than a byte-for-byte server answer. The `confirmation_email` and `copy` fields preserve the full-scope `TIN_MAIL=on` shapes from those tests.
