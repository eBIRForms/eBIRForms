# A2 rehearsal: per-table content digests (M5)

Made by `cargo test -p bir-core --lib a2_rehearsal -- --ignored` at 2026-12-03 00:12 UTC. Digests by `scripts/a2_table_digests.py` (Python 3.9.6, its own sqlite3). Fixtures made by this build's own code (schema 24, v0.2.0's), in temporary folders, except shape 15's released-v0.2.0 database.

## Shape 1: solo (owner PIN, four forms, filed + receipt, eBIRForms BLOB, year facts, overrides, dark theme) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 3bc1e0b851a3 / 5 rows | 3bc1e0b851a3 / 5 rows | yes |
| form_finalizations | 3a602e34dbc1 / 0 rows | 3a602e34dbc1 / 0 rows | yes |
| form_rule_migrations | 41aaf465e125 / 0 rows | 41aaf465e125 / 0 rows | yes |
| form_templates | e36a8ea30504 / 0 rows | e36a8ea30504 / 0 rows | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 / 0 rows | 7f4940e4ddf3 / 0 rows | yes |
| job_queue | e07a995eaae8 / 0 rows | e07a995eaae8 / 0 rows | yes |
| legacy_filed_returns | da26cc47b75c / 1 rows | da26cc47b75c / 1 rows | yes |
| penalties_cache | 852eb072a4da / 0 rows | 852eb072a4da / 0 rows | yes |
| per_year_forms | b47abbfb21c1 / 0 rows | b47abbfb21c1 / 0 rows | yes |
| profile_calendar_events | 8243106005ad / 0 rows | 8243106005ad / 0 rows | yes |
| profile_calendar_links | 52907032ceff / 0 rows | 52907032ceff / 0 rows | yes |
| profiles | a2ccc53dd50b / 4 rows | a2ccc53dd50b / 4 rows | yes |
| receipt_mail_messages | 6a0a634a75ce / 0 rows | 6a0a634a75ce / 0 rows | yes |
| receipt_mail_skips | 8e07a94ed86c / 0 rows | 8e07a94ed86c / 0 rows | yes |
| settings | be61f81d6b06 / 4 rows | be61f81d6b06 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | d0b76930ef76 / 6 rows | d0b76930ef76 / 6 rows | yes |
| submission_receipts | ec428481ce97 / 1 rows | ec428481ce97 / 1 rows | yes |
| submissions | fa51e53a1642 / 1 rows | fa51e53a1642 / 1 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | fa28cbf99c26 / 4 rows | fa28cbf99c26 / 4 rows | yes |
| year_facts | f144541bf54c / 1 rows | f144541bf54c / 1 rows | yes |

- before: integrity_check "ok", user_version 25, rows 27, raw SHA-256 b4ea4602054f
- after: integrity_check "ok", user_version 25, rows 27, raw SHA-256 ea7583dad11c
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 b4ea4602054f equal

## Shape 2: help desk (admin PIN, authenticator, recovery key, six clients) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 084c505d23c2 / 6 rows | 084c505d23c2 / 6 rows | yes |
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
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 2c221e1e4c9e / 6 rows | 2c221e1e4c9e / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 25, raw SHA-256 962c7a2d2e0b
- after: integrity_check "ok", user_version 25, rows 25, raw SHA-256 9625d541be9f
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 962c7a2d2e0b equal

## Shape 3: no saved sign-in, then A (Not mine) and B (admin PIN) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 084c505d23c2 / 6 rows | 084c505d23c2 / 6 rows | yes |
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
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 2c221e1e4c9e / 6 rows | 2c221e1e4c9e / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 25, raw SHA-256 962c7a2d2e0b
- after: integrity_check "ok", user_version 25, rows 25, raw SHA-256 9625d541be9f
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 962c7a2d2e0b equal

## Shape 4: queued returns (three Queued, one Submitted awaiting its email) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | d9a4680af92c / 6 rows | f8d6a8f4664a / 6 rows | NO |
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
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | a024c8f8b363 / 3 rows | a024c8f8b363 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 968a4459f048 / 3 rows | 968a4459f048 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 18, raw SHA-256 4f6a52bef96c
- shape-4 move counts: total 6, started held 1, unsafe queued 0, held drafts 2, submitted 1
- form_drafts intentionally differs: the move demoted two unstarted queued rows to not-sent Drafts and held the one started send
- after: integrity_check "ok", user_version 25, rows 18, raw SHA-256 ed529086cc17
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 fc3c8f7f6fd7 equal

## Shape 6: practice account first, then a real account opens the old lock (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | bd64b4a01602 / 6 rows | bd64b4a01602 / 6 rows | yes |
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
| settings | 83c79d1b8762 / 4 rows | 83c79d1b8762 / 4 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | db376d3cf403 / 3 rows | db376d3cf403 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 8218cece11ed / 6 rows | 8218cece11ed / 6 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 25, raw SHA-256 a221de2be9ee
- after: integrity_check "ok", user_version 25, rows 25, raw SHA-256 2466d6e5e6cd
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 a221de2be9ee equal

## Shape 7: a v22-shaped file (this build's file with the v23/v24 tables dropped and user_version 22) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 423db6dde13d / 2 rows | 423db6dde13d / 2 rows | yes |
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
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 70dae6064df2 / 3 rows | 70dae6064df2 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 14, raw SHA-256 a06aa7f5e15b
- after: integrity_check "ok", user_version 25, rows 14, raw SHA-256 6b76f84c46b3
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 ae44e709fa30 equal

## Shape 8: solo with an authenticator and no PIN (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 423db6dde13d / 2 rows | 423db6dde13d / 2 rows | yes |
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
| settings | afeae7a50283 / 3 rows | afeae7a50283 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | a3370b90084c / 3 rows | a3370b90084c / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 14, raw SHA-256 cc4034196585
- after: integrity_check "ok", user_version 25, rows 14, raw SHA-256 bdddb775720f
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 cc4034196585 equal

## Shape 9a: a taxpayer with no access_mode (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 31cc79db7820 / 1 rows | 31cc79db7820 / 1 rows | yes |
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
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | b8f19b2bbd68 / 1 rows | b8f19b2bbd68 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 6, raw SHA-256 3a1be38be372
- after: integrity_check "ok", user_version 25, rows 6, raw SHA-256 b28719f0fa75
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 3a1be38be372 equal

## Shape 9b: solo with no admin_tin_root (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 8c2b667d05ab / 2 rows | 8c2b667d05ab / 2 rows | yes |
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
| settings | 822652fd1609 / 2 rows | 822652fd1609 / 2 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1a69edf3067a / 3 rows | 1a69edf3067a / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 5389ce556789 / 3 rows | 5389ce556789 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 13, raw SHA-256 6e3f39141cc2
- after: integrity_check "ok", user_version 25, rows 13, raw SHA-256 3028a2b303f9
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 6e3f39141cc2 equal

## Shape 10: a file from an archive restore (foreign help-desk mode and PINs) with two safety files beside it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 150f2fbbe3d4 / 3 rows | 150f2fbbe3d4 / 3 rows | yes |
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
| settings | ea1c5c0cf3b0 / 3 rows | ea1c5c0cf3b0 / 3 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | bd1c84e178ba / 3 rows | bd1c84e178ba / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 8b3f03f722f5 / 3 rows | 8b3f03f722f5 / 3 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 15, raw SHA-256 aac6899fc05e
- after: integrity_check "ok", user_version 25, rows 15, raw SHA-256 c92a85b80aea
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 aac6899fc05e equal

## Shape 11a: an unversioned painted-era file (user_version 0) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 31cc79db7820 / 1 rows | 31cc79db7820 / 1 rows | yes |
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
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | b8f19b2bbd68 / 1 rows | b8f19b2bbd68 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 6, raw SHA-256 509811e306a1
- after: integrity_check "ok", user_version 25, rows 6, raw SHA-256 13d9d170f28f
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 dcb8ae436f58 equal

## Shape 12: a crash -wal with real commits in it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | 31cc79db7820 / 1 rows | 31cc79db7820 / 1 rows | yes |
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
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | d07b52d530e1 / 1 rows | d07b52d530e1 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 6, raw SHA-256 f0705c995dfb
- after: integrity_check "ok", user_version 25, rows 6, raw SHA-256 3bc211b061a7
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 f0705c995dfb equal

## Shape 13: a debug build's bir_data.dev.db beside the real file (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc / 0 rows | a37c993ebadc / 0 rows | yes |
| announcements | 3a84b434900b / 0 rows | 3a84b434900b / 0 rows | yes |
| app_alerts | 95b16f9829d1 / 0 rows | 95b16f9829d1 / 0 rows | yes |
| bir_notices | f270695fd7ad / 0 rows | f270695fd7ad / 0 rows | yes |
| data_providers | 1bd377fa1d64 / 0 rows | 1bd377fa1d64 / 0 rows | yes |
| form_drafts | e414a096ae61 / 1 rows | e414a096ae61 / 1 rows | yes |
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
| settings | 210d9b3d3d22 / 0 rows | 210d9b3d3d22 / 0 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 1bdb85dd19b0 / 3 rows | 1bdb85dd19b0 / 3 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 5e847c4c57f6 / 1 rows | 5e847c4c57f6 / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 6, raw SHA-256 b9bc5fc317b5
- after: integrity_check "ok", user_version 25, rows 6, raw SHA-256 f76e1a124861
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 b9bc5fc317b5 equal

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
| settings | 68971dd6aced / 6 rows | 68971dd6aced / 6 rows | yes |
| setups | b80526df3635 / 0 rows | b80526df3635 / 0 rows | yes |
| sqlite_sequence | 9d975732ac0d / 4 rows | 9d975732ac0d / 4 rows | yes |
| submission_receipts | 415ce7fc6a03 / 0 rows | 415ce7fc6a03 / 0 rows | yes |
| submissions | bcfd1aa11be6 / 0 rows | bcfd1aa11be6 / 0 rows | yes |
| tax_deadlines | f78246c53fc6 / 0 rows | f78246c53fc6 / 0 rows | yes |
| taxpayers | 6cd4af21ca8b / 1 rows | 6cd4af21ca8b / 1 rows | yes |
| year_facts | 9156dfb8d7ed / 0 rows | 9156dfb8d7ed / 0 rows | yes |

- before: integrity_check "ok", user_version 25, rows 14, raw SHA-256 3f5fc7b0cfdb
- after: integrity_check "ok", user_version 25, rows 14, raw SHA-256 e3f5ed7ce46c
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
