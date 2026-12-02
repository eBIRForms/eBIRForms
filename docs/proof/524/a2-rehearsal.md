# A2 rehearsal: per-table content digests (M5)

Made by `cargo test -p bir-core --lib a2_rehearsal -- --ignored` at 2026-12-02 04:22 UTC. Digests by `scripts/a2_table_digests.py` (Python 3.9.6, its own sqlite3). Fixtures made by this build's own code (schema 24, v0.2.0's), in temporary folders.

## Shape 1: solo (owner PIN, four forms, filed + receipt, eBIRForms BLOB, year facts, overrides, dark theme) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 2206b4584274 | 2206b4584274 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | 94b2e3e21995 | 94b2e3e21995 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 70108414cecf | 70108414cecf | yes |
| settings | be61f81d6b06 | be61f81d6b06 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | d0b76930ef76 | d0b76930ef76 | yes |
| submission_receipts | b326e3fa0199 | b326e3fa0199 | yes |
| submissions | 5e1bd0e55066 | 5e1bd0e55066 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | a8ddfa31aeb3 | a8ddfa31aeb3 | yes |
| year_facts | 8b6737d59f74 | 8b6737d59f74 | yes |

- before: integrity_check "ok", user_version 24, rows 27, raw SHA-256 824ae2dbf597
- after: integrity_check "ok", user_version 24, rows 27, raw SHA-256 f64beb905e6a
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 824ae2dbf597 equal

## Shape 2: help desk (admin PIN, authenticator, recovery key, six clients) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | a642b74f6d06 | a642b74f6d06 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 653b0cce3e3d | 653b0cce3e3d | yes |
| settings | 83c79d1b8762 | 83c79d1b8762 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | db376d3cf403 | db376d3cf403 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 59a09f7dabfb | 59a09f7dabfb | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 cde6d5b36c26
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 d8ff18985a11
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 cde6d5b36c26 equal

## Shape 3: no saved sign-in, then A (Not mine) and B (admin PIN) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | a642b74f6d06 | a642b74f6d06 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 653b0cce3e3d | 653b0cce3e3d | yes |
| settings | 83c79d1b8762 | 83c79d1b8762 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | db376d3cf403 | db376d3cf403 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 59a09f7dabfb | 59a09f7dabfb | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 cde6d5b36c26
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 d8ff18985a11
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 cde6d5b36c26 equal

## Shape 4: queued returns (three Queued, one Submitted awaiting its email) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 215e75c042f7 | 215e75c042f7 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | c95fc170d65c | c95fc170d65c | yes |
| settings | afeae7a50283 | afeae7a50283 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | a024c8f8b363 | a024c8f8b363 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 22f62a84ecea | 22f62a84ecea | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 18, raw SHA-256 031ecfa52377
- after: integrity_check "ok", user_version 24, rows 18, raw SHA-256 3855c6b44bb3
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: two untouched queued sends held as Drafts; the one started send stayed Queued exactly as stored (raw SHA-256 intentionally changed)

## Shape 6: practice account first, then a real account opens the old lock (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 38220e1d4ccc | 38220e1d4ccc | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 653b0cce3e3d | 653b0cce3e3d | yes |
| settings | 83c79d1b8762 | 83c79d1b8762 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | db376d3cf403 | db376d3cf403 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 9227a6bf726b | 9227a6bf726b | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 591cf0c242d0
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 fb17d346c4c4
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 591cf0c242d0 equal

## Shape 7: a v22-shaped file (this build's file with the v23/v24 tables dropped and user_version 22) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 245a3b1924ff | 245a3b1924ff | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | c95fc170d65c | c95fc170d65c | yes |
| settings | afeae7a50283 | afeae7a50283 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1a69edf3067a | 1a69edf3067a | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | c98d2f6d26eb | c98d2f6d26eb | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 866df8fefd26
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 8b2bfeb5e72b
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 fd8e2731bb7d equal

## Shape 8: solo with an authenticator and no PIN (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 245a3b1924ff | 245a3b1924ff | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | c95fc170d65c | c95fc170d65c | yes |
| settings | afeae7a50283 | afeae7a50283 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1a69edf3067a | 1a69edf3067a | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 746b2a0558c8 | 746b2a0558c8 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 1bd857262bc6
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 b08ce7540065
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 1bd857262bc6 equal

## Shape 9a: a taxpayer with no access_mode (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 92df1cbd3835 | 92df1cbd3835 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 0a346d5024ab | 0a346d5024ab | yes |
| settings | 210d9b3d3d22 | 210d9b3d3d22 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1bdb85dd19b0 | 1bdb85dd19b0 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 38d47f5d6995 | 38d47f5d6995 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 f34a5f841e8f
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 5f4128efaab9
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 f34a5f841e8f equal

## Shape 9b: solo with no admin_tin_root (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | f132468b6d9d | f132468b6d9d | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | c95fc170d65c | c95fc170d65c | yes |
| settings | 822652fd1609 | 822652fd1609 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1a69edf3067a | 1a69edf3067a | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | fe33d65727ab | fe33d65727ab | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 13, raw SHA-256 34a9563c0f33
- after: integrity_check "ok", user_version 24, rows 13, raw SHA-256 6c5459e3cb28
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 34a9563c0f33 equal

## Shape 10: a file from an archive restore (foreign help-desk mode and PINs) with two safety files beside it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | e391f099f7ec | e391f099f7ec | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | bb1c39fe7615 | bb1c39fe7615 | yes |
| settings | ea1c5c0cf3b0 | ea1c5c0cf3b0 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | bd1c84e178ba | bd1c84e178ba | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 2d3b1352c6d5 | 2d3b1352c6d5 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 15, raw SHA-256 183c6f637689
- after: integrity_check "ok", user_version 24, rows 15, raw SHA-256 26dd51570f7e
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 183c6f637689 equal

## Shape 11a: an unversioned painted-era file (user_version 0) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 46bbb7a9f583 | 46bbb7a9f583 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 0a346d5024ab | 0a346d5024ab | yes |
| settings | 210d9b3d3d22 | 210d9b3d3d22 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1bdb85dd19b0 | 1bdb85dd19b0 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 6809326b39d0 | 6809326b39d0 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 81231579ea7e
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 599050a6910b
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 7a1638881c2f equal

## Shape 12: a crash -wal with real commits in it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 46bbb7a9f583 | 46bbb7a9f583 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | c29da2d2736e | c29da2d2736e | yes |
| settings | 210d9b3d3d22 | 210d9b3d3d22 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1bdb85dd19b0 | 1bdb85dd19b0 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | e1f14f573149 | e1f14f573149 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 b6bf3b40d8fe
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 9bbe54f0c75f
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 b6bf3b40d8fe equal

## Shape 13: a debug build's bir_data.dev.db beside the real file (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 46bbb7a9f583 | 46bbb7a9f583 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | e41d087d4565 | e41d087d4565 | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 0a346d5024ab | 0a346d5024ab | yes |
| settings | 210d9b3d3d22 | 210d9b3d3d22 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | 1bdb85dd19b0 | 1bdb85dd19b0 | yes |
| submission_receipts | 415ce7fc6a03 | 415ce7fc6a03 | yes |
| submissions | bcfd1aa11be6 | bcfd1aa11be6 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | 6809326b39d0 | 6809326b39d0 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 bda8b5795daa
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 eb459a21a38e
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 bda8b5795daa equal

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
- **Still for a Devin Mac with the v0.2.0 build.** "Before" here is this build's open of the copy (the same schema, 24, and the same migrations as v0.2.0); the plan's column taken by the v0.2.0 binary's own open, and the restore through v0.2.0's Settings › Import screen.
- **v0.1.0 (shape 7).** v0.1.0 was the SQLCipher build: its file is encrypted and lives in another folder (macOS `~/Library/Group Containers/group.dev.goldcoders.bir`, Windows `%LOCALAPPDATA%\Taxman\eBIRForms`, Linux `~/.taxman-ebir`; crates/bir-core/src/platform/*.rs, `cfg(feature = "sqlcipher")`), never the plain build's `dev.goldcoders.bir` folder that the claim reads. So no v0.1.0 install reaches the claim as a schema-22 file; shape 7 here is a v22-shaped plain file made by this build. A v0.1.0 backup zip restored by v0.2.0 is already schema 24 by the time the claim sees it.
- **Shapes 4 and 5 (sends).** The three Queued returns going out exactly once each under their own account, and a send killed mid-pipe at the upgrade, need the running app, the worker and the mock relay's log: the A.9 device proof (and A3b's binding), after A3a adds the call sites.
- **Shape 14 on a real disk.** The VM power cut (`echo b > /proc/sysrq-trigger`) at each step runs on the Linux sandbox.
- **Phones.** Shape 1 on the iOS simulator and the Android emulator (their `data_dir()` paths).
