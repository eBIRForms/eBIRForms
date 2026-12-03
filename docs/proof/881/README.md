# Issue 881: first-open device-store lock proof

The visible race is intermittent. On this Windows machine the unpatched reproduction merge passed 20/20 first sign-ins and the patched merge also passed 20/20; neither set showed the migration page or wrote `database is locked` to an app log. The deterministic proof is therefore the unit regression in `crates/bir-core/src/rooms.rs`.

Before the fix, that test injected one `database is locked` answer into the first device-store configuration attempt and failed with:

```text
the first open did not retry a transient creation lock: device store: database is locked
```

After the fix the same test passed. The surrounding device-store regression filter passed 7/7, including the existing lost, unreadable, and newer-store cases, so a really damaged store remains user-visible.

The colliding production openers are:

- `crates/bir-core/src/legacy_claim/mod.rs:621` — `LegacyClaim::at` opens the device store.
- `crates/bir-app-api/src/session.rs:1231` — `lookup_room_id` opens the device store.

Both enter `crates/bir-core/src/rooms.rs` `DeviceStore::open` (`origin/main` line 428).

`before-summary.tsv` and `after-summary.tsv` are the 20-run recipe receipts. The before binary was built from the local-only reproduction merge `7fed171e` (main plus approved sign-in fixes #876 and #873). The after binary was built from local-only reproduction merge `d2463362`, the same base plus the retry fix. Those merges were never pushed. Full screen recordings and GIFs are on the unmerged `proof-media/887` branch under `windows/`.

![Before](signin-before.png)

![After](signin-after.png)
