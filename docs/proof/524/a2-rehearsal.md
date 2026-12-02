# A2 rehearsal: per-table content digests (M5)

Made by `cargo test -p bir-core --lib a2_rehearsal -- --ignored` at 2026-12-02 02:23 UTC. Digests by `scripts/a2_table_digests.py` (Python 3.9.6, its own sqlite3). Fixtures made by this build's own code (schema 24, v0.2.0's), in temporary folders.

## Shape 1: solo (owner PIN, four forms, filed + receipt, eBIRForms BLOB, year facts, overrides, dark theme) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 378e69d7af95 | 378e69d7af95 | yes |
| form_finalizations | 3a602e34dbc1 | 3a602e34dbc1 | yes |
| form_rule_migrations | 41aaf465e125 | 41aaf465e125 | yes |
| form_templates | e36a8ea30504 | e36a8ea30504 | yes |
| inbox_oauth_tokens | 7f4940e4ddf3 | 7f4940e4ddf3 | yes |
| job_queue | e07a995eaae8 | e07a995eaae8 | yes |
| legacy_filed_returns | ae351f3d205e | ae351f3d205e | yes |
| penalties_cache | 852eb072a4da | 852eb072a4da | yes |
| per_year_forms | b47abbfb21c1 | b47abbfb21c1 | yes |
| profile_calendar_events | 8243106005ad | 8243106005ad | yes |
| profile_calendar_links | 52907032ceff | 52907032ceff | yes |
| profiles | 70108414cecf | 70108414cecf | yes |
| settings | be61f81d6b06 | be61f81d6b06 | yes |
| setups | b80526df3635 | b80526df3635 | yes |
| sqlite_sequence | d0b76930ef76 | d0b76930ef76 | yes |
| submission_receipts | 641cb31d9eb1 | 641cb31d9eb1 | yes |
| submissions | 8261b1fbbb76 | 8261b1fbbb76 | yes |
| tax_deadlines | f78246c53fc6 | f78246c53fc6 | yes |
| taxpayers | fec2f23c2d31 | fec2f23c2d31 | yes |
| year_facts | 0a7cee96f0f0 | 0a7cee96f0f0 | yes |

- before: integrity_check "ok", user_version 24, rows 27, raw SHA-256 361945e60160
- after: integrity_check "ok", user_version 24, rows 27, raw SHA-256 f91a5a810545
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 361945e60160 equal

## Shape 2: help desk (admin PIN, authenticator, recovery key, six clients) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | b4b754ba2c0f | b4b754ba2c0f | yes |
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
| taxpayers | 1390a12601b6 | 1390a12601b6 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 82c5b04658be
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 ae8173458821
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 82c5b04658be equal

## Shape 3: no saved sign-in, then A (Not mine) and B (admin PIN) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | dbcb12352860 | dbcb12352860 | yes |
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
| taxpayers | 5243c630ade0 | 5243c630ade0 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 9cbe2938a8c8
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 a70fc8b93a34
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 9cbe2938a8c8 equal

## Shape 4: queued returns (three Queued, one Submitted awaiting its email) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | a6dc0a9f371e | a6dc0a9f371e | yes |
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
| taxpayers | 320caa970814 | 320caa970814 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 18, raw SHA-256 4cd6a6bb1a8d
- after: integrity_check "ok", user_version 24, rows 18, raw SHA-256 30434dccc992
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
| form_drafts | dbcb12352860 | dbcb12352860 | yes |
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
| taxpayers | 5243c630ade0 | 5243c630ade0 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 25, raw SHA-256 9cbe2938a8c8
- after: integrity_check "ok", user_version 24, rows 25, raw SHA-256 a70fc8b93a34
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 9cbe2938a8c8 equal

## Shape 7: a v22-shaped file (this build's file with the v23/v24 tables dropped and user_version 22) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | e3da17cf4b2b | e3da17cf4b2b | yes |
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
| taxpayers | e869e510131d | e869e510131d | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 b98d1e6455fb
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 c291625e53ea
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 8ebbf4262efc equal

## Shape 8: solo with an authenticator and no PIN (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 453990b651d2 | 453990b651d2 | yes |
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
| taxpayers | c957853e87b3 | c957853e87b3 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 14, raw SHA-256 3b727fceee65
- after: integrity_check "ok", user_version 24, rows 14, raw SHA-256 2fb3c935b349
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 3b727fceee65 equal

## Shape 9a: a taxpayer with no access_mode (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | f8ed4d800994 | f8ed4d800994 | yes |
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
| taxpayers | e1c3e2f4eeb5 | e1c3e2f4eeb5 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 5405ba970bab
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 576742fa9dc4
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 5405ba970bab equal

## Shape 9b: solo with no admin_tin_root (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 453990b651d2 | 453990b651d2 | yes |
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
| taxpayers | c2e117ff34b0 | c2e117ff34b0 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 13, raw SHA-256 482557c37bb4
- after: integrity_check "ok", user_version 24, rows 13, raw SHA-256 b324069def69
- step-6 keys, before: {"buwiz_server_url":"https://old.example"}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 482557c37bb4 equal

## Shape 10: a file from an archive restore (foreign help-desk mode and PINs) with two safety files beside it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 47bacfb77756 | 47bacfb77756 | yes |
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
| taxpayers | 2a8f1f66906c | 2a8f1f66906c | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 15, raw SHA-256 57a77a61cd81
- after: integrity_check "ok", user_version 24, rows 15, raw SHA-256 0af13425a553
- step-6 keys, before: {}, after: {"hand_to_clients":"on"}
- restored by this build's Import: raw SHA-256 57a77a61cd81 equal

## Shape 11a: an unversioned painted-era file (user_version 0) (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 5ea24f4d0e1c | 5ea24f4d0e1c | yes |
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
| taxpayers | 8df30513a4ca | 8df30513a4ca | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 1d50f5a7a2fc
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 f1da02c6081f
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 6616acf3e7e5 equal

## Shape 12: a crash -wal with real commits in it (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 5ea24f4d0e1c | 5ea24f4d0e1c | yes |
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
| taxpayers | 7dc8e6262e75 | 7dc8e6262e75 | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 a05e15c0ca24
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 43ea6fdab53d
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 a05e15c0ca24 equal

## Shape 13: a debug build's bir_data.dev.db beside the real file (PASS)

| table | before | after | equal |
|---|---|---|---|
| amendment_snapshots | a37c993ebadc | a37c993ebadc | yes |
| announcements | 3a84b434900b | 3a84b434900b | yes |
| app_alerts | 95b16f9829d1 | 95b16f9829d1 | yes |
| bir_notices | f270695fd7ad | f270695fd7ad | yes |
| data_providers | 1bd377fa1d64 | 1bd377fa1d64 | yes |
| form_drafts | 5ea24f4d0e1c | 5ea24f4d0e1c | yes |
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
| taxpayers | 8df30513a4ca | 8df30513a4ca | yes |
| year_facts | 9156dfb8d7ed | 9156dfb8d7ed | yes |

- before: integrity_check "ok", user_version 24, rows 6, raw SHA-256 28b4362c9eb4
- after: integrity_check "ok", user_version 24, rows 6, raw SHA-256 962a14358cbd
- step-6 keys, before: {}, after: {"hand_to_clients":"off"}
- restored by this build's Import: raw SHA-256 28b4362c9eb4 equal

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
