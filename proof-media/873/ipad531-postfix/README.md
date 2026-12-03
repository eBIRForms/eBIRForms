# iPad post-fix recapture for #531

App commit: `58c84829f60dbf25362e77875a53ac96eb1452d8` (PR #873 head)  
Kit commit: `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; `nsh 0.6.1 (c47f05e)`  
Device: iPad Pro 11-inch (M5) simulator, iOS 27.0  
Driver: gpui-agent-cli 0.5.0, loopback mock-account sign-in, scratch database only.

The recording starts after the mock sign-in code step, so no sign-in code is visible. The owner PIN is an invented throwaway value and appears only as masked digits.

| check | result | evidence |
|---|---|---|
| Set-PIN page portrait, nothing cut off | MET | `set-pin-portrait.png`, `setpin-portrait.tree.json` |
| Set-PIN page landscape, nothing cut off | MET | `set-pin-landscape.png`, `setpin-landscape.tree.json` |
| Lock page portrait, nothing cut off | MET | `lock-portrait.png`, `lock-portrait.tree.json` |
| Lock page landscape, nothing cut off | MET | `lock-landscape.png`, `lock-landscape.tree.json` |
| Locked with first-run setup unfinished shows only the lock page | MET | `after-relaunch.tree.json` has `owner-lock-page` and neither `set-pin-page` nor setup controls |
| After owner PIN is set, the app is not blank | MET | `after-finish.tree.json` has setup controls; receipts/finish-setpin.receipt.json passes |

Bounds read from the trees:

| page / orientation | root | page bounds | rightmost control | bottom control |
|---|---:|---:|---:|---:|
| Set PIN portrait | 834x1210 | x 193-641, y 376-910 | 617 | 869 |
| Set PIN landscape | 1210x834 | x 381-829, y 188-722 | 805 | 681 |
| Lock portrait | 834x1210 | x 193-641, y 382-904 | 617 | 863 |
| Lock landscape | 1210x834 | x 381-829, y 194-716 | 805 | 675 |

All listed controls are inside the root bounds in both orientations.

Media:

- GIF (7.2 s, 238 KiB): `ipad531-lock-rotate.gif`
- Orientation clip: `ipad531-lock-rotate.mp4`
- Full post-fix capture: `ipad531-postfix.mp4`

Receipts are under `receipts/`; the exact gpui-agent recipes used for this recapture are under `recipes/`.
