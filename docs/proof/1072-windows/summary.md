# Windows #1072/#909 older-data proof

Tree: main df7f5c38 + pull/1072/head 8408093d + pull/909/head 71e084ff, merged cleanly as local 877d5f5c7a; no conflicted files.

- row1-1: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row1-2: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row1-3: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row3-1: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row3-2: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row3-3: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.
- row4-1: PASS; runner exit 0; aside exactly one in room=True; device-wide migrated count=0; legacy bir_data.db present=False.

Held-row verdict: not a batch fault. The owner PIN page came first; the following TIN+PIN page is the help-desk fixture room sign-in. After release/relaunch the deferred leftover moved inside the claiming room, none device-wide, with SHA-256 equal to the safety zip raw entry.

Mock accounts only; no auth bypass; EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1.
