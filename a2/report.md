# A2 rehearsal: per-table content digests (M5)

Made by `cargo test -p bir-core --lib a2_rehearsal -- --ignored` at 2026-12-03 23:04 UTC. Digests by `scripts/a2_table_digests.py` (Python 3.9.6, its own sqlite3). Fixtures made by this build's own code (schema 24, v0.2.0's), in temporary folders, except shape 15's released-v0.2.0 database.

## Shape 1: solo (owner PIN, four forms, filed + receipt, eBIRForms BLOB, year facts, overrides, dark theme) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 3fe7248373f5 / 5 rows | 3fe7248373f5 / 5 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | bcc017888d2d / 1 rows | bcc017888d2d / 1 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | a2ccc53dd50b / 4 rows | a2ccc53dd50b / 4 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | be61f81d6b06 / 4 rows | be61f81d6b06 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | d0b76930ef76 / 6 rows | d0b76930ef76 / 6 rows | yes |
| submission_receipts | 138c0c8adaff / 1 rows | 138c0c8adaff / 1 rows | yes |
| submissions | ac1113f42194 / 1 rows | ac1113f42194 / 1 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 44f79309697e / 4 rows | 44f79309697e / 4 rows | yes |
| year_facts | 228ea19a24f2 / 1 rows | 228ea19a24f2 / 1 rows | yes |

- before: integrity_check "ok", user_version 28, rows 28, raw SHA-256 e58638cbd3e0
- after: integrity_check "ok", user_version 28, rows 28, raw SHA-256 88d1262932e8
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 e58638cbd3e0 equal

## Shape 2: help desk (admin PIN, authenticator, recovery key, six clients) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | a0f4343f6c0a / 6 rows | a0f4343f6c0a / 6 rows | yes |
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
| profiles | a71681b02ddf / 6 rows | a71681b02ddf / 6 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 1fcafb2b90fe / 6 rows | 1fcafb2b90fe / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 26, raw SHA-256 dc595bbbd44a
- after: integrity_check "ok", user_version 28, rows 26, raw SHA-256 7499b8b0dda0
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 dc595bbbd44a equal

## Shape 3: no saved sign-in, then A (Not mine) and B (admin PIN) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | a0f4343f6c0a / 6 rows | a0f4343f6c0a / 6 rows | yes |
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
| profiles | a71681b02ddf / 6 rows | a71681b02ddf / 6 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 1fcafb2b90fe / 6 rows | 1fcafb2b90fe / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 26, raw SHA-256 dc595bbbd44a
- after: integrity_check "ok", user_version 28, rows 26, raw SHA-256 7499b8b0dda0
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 dc595bbbd44a equal

## Shape 4: queued returns (three Queued, one Submitted awaiting its email) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | d46232e29cd7 / 6 rows | 6501e9a6c432 / 6 rows | NO |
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
| profiles | 1f8c901eaec6 / 3 rows | 1f8c901eaec6 / 3 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | a024c8f8b363 / 3 rows | a024c8f8b363 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | d0bc7c83c40c / 3 rows | d0bc7c83c40c / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 19, raw SHA-256 c226e8f9c26c
- shape-4 move counts: total 6, started held 1, unsafe queued 0, held drafts 2, submitted 1
- form_drafts intentionally differs: the move demoted two unstarted queued rows to not-sent Drafts and held the one started send
- after: integrity_check "ok", user_version 28, rows 19, raw SHA-256 063201f0dfb3
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 f448de14be13 equal

## Shape 6: practice account first, then a real account opens the old lock (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 49d3856e5449 / 6 rows | 49d3856e5449 / 6 rows | yes |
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
| profiles | a71681b02ddf / 6 rows | a71681b02ddf / 6 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | e34a51bb2553 / 6 rows | e34a51bb2553 / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 26, raw SHA-256 9fa4c45b7faa
- after: integrity_check "ok", user_version 28, rows 26, raw SHA-256 7fbc78b00ea0
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 9fa4c45b7faa equal

## Shape 7: a v22-shaped file (this build's file with the v23/v24 tables dropped and user_version 22) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 926c34f127cf / 2 rows | 926c34f127cf / 2 rows | yes |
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
| profiles | 1f8c901eaec6 / 3 rows | 1f8c901eaec6 / 3 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 55784588eaf1 / 3 rows | 55784588eaf1 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 15, raw SHA-256 24d768813ec3
- after: integrity_check "ok", user_version 28, rows 15, raw SHA-256 0a36a8139fcb
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 9cbee523f16c equal

## Shape 8: solo with an authenticator and no PIN (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 926c34f127cf / 2 rows | 926c34f127cf / 2 rows | yes |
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
| profiles | 1f8c901eaec6 / 3 rows | 1f8c901eaec6 / 3 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 63ca138d034d / 3 rows | 63ca138d034d / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 15, raw SHA-256 40fd4426e702
- after: integrity_check "ok", user_version 28, rows 15, raw SHA-256 6601e3657edd
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 40fd4426e702 equal

## Shape 9a: a taxpayer with no access_mode (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 6ab44da1457c / 1 rows | 6ab44da1457c / 1 rows | yes |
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
| profiles | 3fc66f84b303 / 1 rows | 3fc66f84b303 / 1 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 3a9c88460144 / 1 rows | 3a9c88460144 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 7, raw SHA-256 dc8bbb4ebf2e
- after: integrity_check "ok", user_version 28, rows 7, raw SHA-256 8db2956b9fc9
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 dc8bbb4ebf2e equal

## Shape 9b: solo with no admin_tin_root (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 2e9f98dbd591 / 2 rows | 2e9f98dbd591 / 2 rows | yes |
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
| profiles | 1f8c901eaec6 / 3 rows | 1f8c901eaec6 / 3 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 822652fd1609 / 2 rows | 822652fd1609 / 2 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 8bdd6bb0f64b / 3 rows | 8bdd6bb0f64b / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 14, raw SHA-256 f63fa24a5e02
- after: integrity_check "ok", user_version 28, rows 14, raw SHA-256 6bf1f89d98af
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 f63fa24a5e02 equal

## Shape 10: a file from an archive restore (foreign help-desk mode and PINs) with two safety files beside it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 4a1d4d68b4a0 / 3 rows | 4a1d4d68b4a0 / 3 rows | yes |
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
| profiles | d8f7cd202565 / 3 rows | d8f7cd202565 / 3 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | ea1c5c0cf3b0 / 3 rows | ea1c5c0cf3b0 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | bd1c84e178ba / 3 rows | bd1c84e178ba / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 0ae2ea409ba5 / 3 rows | 0ae2ea409ba5 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 16, raw SHA-256 51b8e29b248d
- after: integrity_check "ok", user_version 28, rows 16, raw SHA-256 dc9ac20eac68
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 51b8e29b248d equal

## Shape 11a: an unversioned painted-era file (user_version 0) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 8f9510a196a4 / 1 rows | 8f9510a196a4 / 1 rows | yes |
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
| profiles | 3fc66f84b303 / 1 rows | 3fc66f84b303 / 1 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | cc4ff5ddd461 / 1 rows | cc4ff5ddd461 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 7, raw SHA-256 39e2aef8318a
- after: integrity_check "ok", user_version 28, rows 7, raw SHA-256 c82dde101533
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 80c9fe94d5c9 equal

## Shape 12: a crash -wal with real commits in it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 0c43395e811c / 1 rows | 0c43395e811c / 1 rows | yes |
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
| profiles | dc55d7a7f02c / 1 rows | dc55d7a7f02c / 1 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 6f961b4b30c7 / 1 rows | 6f961b4b30c7 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 7, raw SHA-256 0cd679d98b5e
- after: integrity_check "ok", user_version 28, rows 7, raw SHA-256 95cba0bb968a
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 0cd679d98b5e equal

## Shape 13: a debug build's bir_data.dev.db beside the real file (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 0c43395e811c / 1 rows | 0c43395e811c / 1 rows | yes |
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
| profiles | 3fc66f84b303 / 1 rows | 3fc66f84b303 / 1 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | f380113f00dd / 1 rows | f380113f00dd / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 7, raw SHA-256 bad673e5d0cc
- after: integrity_check "ok", user_version 28, rows 7, raw SHA-256 66ca1d83cb2d
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 bad673e5d0cc equal

## Shape 15: the released v0.2.0 macOS app's own PIN-locked database (one taxpayer, one edited 0619E draft) (PASS)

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
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| schema_feature_gates | 7bdb05078bde / 1 rows | 7bdb05078bde / 1 rows | yes |
| settings | 68971dd6aced / 6 rows | 68971dd6aced / 6 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 9dd3a5a1f0d3 / 5 rows | 9dd3a5a1f0d3 / 5 rows | yes |
| submission_receipts | a413a0561f72 / 0 rows | a413a0561f72 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 6cd4af21ca8b / 1 rows | 6cd4af21ca8b / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 28, rows 16, raw SHA-256 91931df129c8
- after: integrity_check "ok", user_version 28, rows 16, raw SHA-256 41b5feb441da
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 2300e8626ff7 equal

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
