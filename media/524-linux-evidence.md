# 524 Linux proof evidence (95b63598)

Driven by hand through gpui-agent on Linux, mock accounts (gate on, no auth bypass), dry-run, scratch device.

## Hole row (first-claim): REPRODUCED — yes
Sign-in account-a@example.com, owner PIN 2468 set, setup UNANSWERED, nothing saved (empty room da9db5f0).
LOCKED fixture planted at device root (PIN 1357). Relaunch: `legacy-unlock`/`legacy-unlock-pin` come FIRST,
no owner-lock-page anywhere. Typed 1357 once: landed directly in Home as owner — `frame`, `home`,
`home-dashboard`, `due-11111111400000-0619E-2026-11` — 2468 never typed, never asked. Legacy file consumed
into the room (bir_data.migrated-20261204T120939270Z.db aside). NOTE: with setup-solo answered before the
kill the owner-lock-page comes first instead — the hole needs the room truly unstarted.

## Row 1 (unlocked fixture): PASS
Sign-in, PIN 1357, solo, one taxpayer saved (profile.save Juana Santos, verified in profile.list).
UNLOCKED fixture planted. Relaunch: owner-lock-page FIRST (owner-lock-pin/heading, lock-forgot, lock-sign-out);
zero migration/offer/legacy ids; zero frame/home ids behind it. SHA-256 before = after relaunch + 60 s on the
lock page: 2092b6e098a5a8161eb9a96da19afe...

## Row 2 (locked fixture): PASS
Same setup. LOCKED fixture. Relaunch: owner-lock-page first; NO legacy-unlock page, zero legacy/migration/offer
ids, zero frame/home ids. SHA-256 unchanged after relaunch + 60 s on the lock page: b432864f0de8cc39eba655b91d684d...
No wrong-try counted (no old-PIN UI exists to type into; function-level refusal proven by the branch's own tests).

## Media caveat
The ffmpeg x11grab recording (proof-recording.mp4) captured only the desktop wallpaper: the dockerized GTK
window is not composited onto the visible X screen (same reason scrot/xwd show no window). The gpui-agent
semantic tree IS the authoritative evidence here; row2-lock-tree.json is the full row-2 tree dump.
