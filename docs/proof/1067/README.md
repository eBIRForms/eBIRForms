# #1067 interrupted legacy-move proof

macOS, mock loopback accounts, scratch data, dry-run transport. The driven app binary was built from `d08ce3add5490763f262c235e14cc018fc5059da`; the location-neutral test assertion beside this proof is `bc14ae5b` (test-only). Pinned NSH 0.6.1 (`88cc9f2`).

A real macOS process was killed with SIGKILL in each window, relaunched, and answered with the correct old legacy PIN `1357`:

| cut | bytes at cut | state after kill | final state | PIN to frame |
|---|---:|---|---|---:|
| safety zip partial | 1,065,001 | `unlocked` | `done` | 38.926 s |
| room copy WAL | 1,306,096 | `copied` | `done` | 35.486 s |

For both cuts the relaunch showed the legacy-unlock page, the correct old PIN opened the data, `hash_checked` and `open_checked` finished true, and Home showed the fixture taxpayer data. The exact original bytes were preserved safely in these runs; the assertions do not depend on the preservation being the device-wide `bir_data.migrated-*.db` location.

- `zip-relaunched-unlock.png`, `zip-final-home.png`: the zip-cut relaunch and completed frame.
- `room-relaunched-unlock.png`, `room-final-home.png`: the room-copy-cut relaunch and completed frame.
- `zip-receipt.json`, `room-receipt.json`: harness receipts with machine-local paths and the scratch PIN hash redacted.
- Full media: `proof-media/1070` (`media/pr1070-legacy-cuts.mp4`, `media/pr1070-legacy-cuts.gif`).
