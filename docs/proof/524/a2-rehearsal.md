# A2 rehearsal: per-table content digests (M5)

Made by `cargo test -p bir-core --lib a2_rehearsal -- --ignored` at 2026-12-02 14:43 UTC. Digests by `scripts/a2_table_digests.py` (Python 3.9.6, its own sqlite3). Fixtures made by this build's own code (schema 24, v0.2.0's), in temporary folders, except shape 15's released-v0.2.0 database.

## Shape 1: solo (owner PIN, four forms, filed + receipt, eBIRForms BLOB, year facts, overrides, dark theme) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | f3a513543ee2 / 5 rows | f3a513543ee2 / 5 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | ec714eed9346 / 1 rows | ec714eed9346 / 1 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 70108414cecf / 4 rows | 70108414cecf / 4 rows | yes |
| settings | be61f81d6b06 / 4 rows | be61f81d6b06 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | d0b76930ef76 / 6 rows | d0b76930ef76 / 6 rows | yes |
| submission_receipts | 7b11017ccf5f / 1 rows | 7b11017ccf5f / 1 rows | yes |
| submissions | 90ed3294072f / 1 rows | 90ed3294072f / 1 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 11cc789d0e91 / 4 rows | 11cc789d0e91 / 4 rows | yes |
| year_facts | 16fafaa17320 / 1 rows | 16fafaa17320 / 1 rows | yes |

- before: integrity_check "ok", user_version 24, rows 27, raw SHA-256 43cdf7d2c6ac
- after: integrity_check "ok", user_version 24, rows 27, raw SHA-256 6fbb4ca4955e
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 43cdf7d2c6ac equal

## Shape 2: help desk (admin PIN, authenticator, recovery key, six clients) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | c0701eb63507 / 6 rows | c0701eb63507 / 6 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 653b0cce3e3d / 6 rows | 653b0cce3e3d / 6 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 26fbb2802102 / 6 rows | 26fbb2802102 / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 36cedf433ef7
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 54913f9fdfb1
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 36cedf433ef7 equal

## Shape 3: no saved sign-in, then A (Not mine) and B (admin PIN) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | c0701eb63507 / 6 rows | c0701eb63507 / 6 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 653b0cce3e3d / 6 rows | 653b0cce3e3d / 6 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 26fbb2802102 / 6 rows | 26fbb2802102 / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 36cedf433ef7
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 54913f9fdfb1
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 36cedf433ef7 equal

## Shape 4: queued returns (three Queued, one Submitted awaiting its email) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 89737998627d / 6 rows | b1e0340a6098 / 6 rows | NO |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | c95fc170d65c / 3 rows | c95fc170d65c / 3 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | a024c8f8b363 / 3 rows | a024c8f8b363 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 17a8635e2c2e / 3 rows | 17a8635e2c2e / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 18, raw SHA-256 b514374bd1f9
- shape-4 move counts: total 6, started held 1, unsafe queued 0, held drafts 2, submitted 1
- form_drafts intentionally differs: the move demoted two unstarted queued rows to not-sent Drafts and held the one started send
- after: integrity_check "ok", user_version 24, rows 18, raw SHA-256 40c8f2b7f0c2
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: two untouched queued sends held as Drafts; the one started send stayed Queued exactly as stored (raw SHA-256 intentionally changed)

## Shape 6: practice account first, then a real account opens the old lock (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 010ac6f70a72 / 6 rows | 010ac6f70a72 / 6 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 653b0cce3e3d / 6 rows | 653b0cce3e3d / 6 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 598216ff7b42 / 6 rows | 598216ff7b42 / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 f7b69a1272c9
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 c88923563786
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 f7b69a1272c9 equal

## Shape 7: a v22-shaped file (this build's file with the v23/v24 tables dropped and user_version 22) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | d7f1322cb5d2 / 2 rows | d7f1322cb5d2 / 2 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | c95fc170d65c / 3 rows | c95fc170d65c / 3 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 2f8c26eb28ca / 3 rows | 2f8c26eb28ca / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 df4d13d901cb
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 d541614a4b7b
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 18b33080b6ad equal

## Shape 8: solo with an authenticator and no PIN (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | abc708146d3e / 2 rows | abc708146d3e / 2 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | c95fc170d65c / 3 rows | c95fc170d65c / 3 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 1b093b71ff71 / 3 rows | 1b093b71ff71 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 042bdde44dc7
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 d626fc2db595
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 042bdde44dc7 equal

## Shape 9a: a taxpayer with no access_mode (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | ae8695dcdcb5 / 1 rows | ae8695dcdcb5 / 1 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 0a346d5024ab / 1 rows | 0a346d5024ab / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | dfa697fd5378 / 1 rows | dfa697fd5378 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 d8287db6214b
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 111bf4180a14
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 d8287db6214b equal

## Shape 9b: solo with no admin_tin_root (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | abc708146d3e / 2 rows | abc708146d3e / 2 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | c95fc170d65c / 3 rows | c95fc170d65c / 3 rows | yes |
| settings | 822652fd1609 / 2 rows | 822652fd1609 / 2 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 2dab0761723b / 3 rows | 2dab0761723b / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 13, raw SHA-256 0c02caf128e4
- after: integrity_check "ok", user_version 24, rows 13, raw SHA-256 19a558540493
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 0c02caf128e4 equal

## Shape 10: a file from an archive restore (foreign help-desk mode and PINs) with two safety files beside it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | e3beff82d6b9 / 3 rows | e3beff82d6b9 / 3 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | bb1c39fe7615 / 3 rows | bb1c39fe7615 / 3 rows | yes |
| settings | ea1c5c0cf3b0 / 3 rows | ea1c5c0cf3b0 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | bd1c84e178ba / 3 rows | bd1c84e178ba / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | abcecdb1347a / 3 rows | abcecdb1347a / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 15, raw SHA-256 0d9a14511d91
- after: integrity_check "ok", user_version 24, rows 15, raw SHA-256 452c5c84b488
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 0d9a14511d91 equal

## Shape 11a: an unversioned painted-era file (user_version 0) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 6e8b84e9cad5 / 1 rows | 6e8b84e9cad5 / 1 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 0a346d5024ab / 1 rows | 0a346d5024ab / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 06a46f43ce3d / 1 rows | 06a46f43ce3d / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 8d2c22682975
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 d95610ad44d2
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 959b288f573c equal

## Shape 12: a crash -wal with real commits in it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 6e8b84e9cad5 / 1 rows | 6e8b84e9cad5 / 1 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | c29da2d2736e / 1 rows | c29da2d2736e / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | a6586abac040 / 1 rows | a6586abac040 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 45dcd78ed233
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 b03cae953d7a
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 45dcd78ed233 equal

## Shape 13: a debug build's bir_data.dev.db beside the real file (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 6e8b84e9cad5 / 1 rows | 6e8b84e9cad5 / 1 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | 0a346d5024ab / 1 rows | 0a346d5024ab / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 06a46f43ce3d / 1 rows | 06a46f43ce3d / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 94daee0c745f
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 7096d7b12096
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 94daee0c745f equal

## Shape 15: the released v0.2.0 macOS app's own database (one taxpayer, one edited 0619E draft) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 5f3b3d051450 / 1 rows | 5f3b3d051450 / 1 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | e41d087d4565 / 0 rows | e41d087d4565 / 0 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | bdb1c4a2c393 / 1 rows | bdb1c4a2c393 / 1 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | d386cc160e3a / 1 rows | d386cc160e3a / 1 rows | yes |
| settings | bd55389fdaa5 / 5 rows | bd55389fdaa5 / 5 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 9d975732ac0d / 4 rows | 9d975732ac0d / 4 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 017314927643 / 1 rows | 017314927643 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 24, rows 13, raw SHA-256 e3c05ec3de32
- after: integrity_check "ok", user_version 24, rows 13, raw SHA-256 d4ebc7301dd5
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 e3c05ec3de32 equal

## Shape 11b: an encrypted painted-era file (PASS)

- permanent (not plain SQLite): true; file byte for byte: true; no room made by the claim; the note: Tax profiles from an earlier version of eBIRForms could not be moved (the file is encrypted by an older version, or is not a database). They are still on this device, unchanged. Write to support@buwiz.com.

## Shape 14: power loss at each step (in-process cut after each fsync boundary, shape 1) (PASS)

- cut after AfterUnlockRecorded: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterZipWritten: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterCopyRecorded: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterRoomDir: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterLink: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterUnlink: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterSafetyFiles: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterMoveRecorded: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterRoomRow: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterHashChecked: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterFixups: cut; resumed to Done with every table equal to its before, one zip: true
- cut after AfterOpenChecked: cut; resumed to Done with every table equal to its before, one zip: true

## Not run here, and where it runs

- **Done here: the undo by v0.2.0's own code.** `scripts/a2_old_release_restore.sh v0.2.0 <zips> <work>` builds a test from the v0.2.0 tag that restores every zip this run kept (`A2_REHEARSAL_ZIPS`) with that release's own `import::stage_database_zip` (which runs its `check_restorable_database`) and `StagedDatabase::install`, the two calls its `restore_staged_database` makes: each restored file's raw SHA-256 equals the recorded `raw_sha256`, and v0.2.0 opens it. Output: `a2-rehearsal-v0.2.0-restore.txt` beside this file.
- **Still for a Devin Mac with the v0.2.0 build.** Shape 15's file was produced by the released v0.2.0 macOS app itself (scratch data only) and its move is rehearsed here with per-table counts. Not yet done: the restore through v0.2.0's Settings › Import screen.
- **v0.1.0 (shape 7).** v0.1.0 was the SQLCipher build: its file is encrypted and lives in another folder (macOS `~/Library/Group Containers/group.dev.goldcoders.bir`, Windows `%LOCALAPPDATA%\Taxman\eBIRForms`, Linux `~/.taxman-ebir`; crates/bir-core/src/platform/*.rs, `cfg(feature = "sqlcipher")`), never the plain build's `dev.goldcoders.bir` folder that the claim reads. So no v0.1.0 install reaches the claim as a schema-22 file; shape 7 here is a v22-shaped plain file made by this build. A v0.1.0 backup zip restored by v0.2.0 is already schema 24 by the time the claim sees it.
- **Shapes 4 and 5 (sends).** The three Queued returns going out exactly once each under their own account, and a send killed mid-pipe at the upgrade, need the running app, the worker and the mock relay's log: the A.9 device proof (and A3b's binding), after A3a adds the call sites.
- **Shape 14 on a real disk.** The VM power cut (`echo b > /proc/sysrq-trigger`) at each step runs on the Linux sandbox.
- **Phones.** Shape 1 on the iOS simulator and the Android emulator (their `data_dir()` paths).
