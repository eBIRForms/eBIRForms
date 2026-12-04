# The recovery key after the fix — where it can be typed, and what it does

Real app on the fix head `5efbd4e3f`, macOS, mock accounts, no auth bypass; host behavior pinned by
the owner-lock tests in `crates/bir-app-api/src/owner_lock_module.rs`.

## Where the old install's recovery key can be typed at all

| page | can the key be typed? | evidence |
|---|---|---|
| (a) owner PIN page after a relaunch | **No.** PIN cells, "Forgot PIN?" (the email-reset path — no key box anywhere), "Not you? Sign out", "Client sign-in". Nothing accepts a key. | rk-owner-page-no-key-box.png |
| (b) the Sign in page that "Client sign-in" brings up | Only after typing the admin TIN 000-000-000 and clicking "Forgot PIN?": then the recovery-key box appears (SignIn.tsx, `forgot && forAdmin`). A taxpayer TIN never shows it. Driving it is harness-blocked (the runner refuses presses on `auth-forgot` in every recipe kind); the host behavior below is test-pinned. | code + host tests |
| (c) anywhere else | No — `auth-recovery` exists only on the Sign-in page. | code |

## What the key does when typed there (host-pinned)

`use_recovery_key` matches the hash, unlocks the room **as the owner** and deletes the key
(single use). So yes: the owner room opens without the owner PIN, the person is the admin
(open session, no legacy admin code), and no new owner PIN is forced — the room simply keeps
the PIN it has. A person holding only the handed-over device and not the key gets nowhere:
every legacy verb refuses and the owner PIN is not bypassed.

## In a fresh account room

A recovery key can exist: one is written at help-desk setup (and at the change-to-help-desk
verbs) and the person can regenerate it (`create_recovery_key`); `has_recovery_key` reads true.
The key is the written-down owner proof — it is not a legacy administrator code and the fix
does not retire it.

## H4 (owner PIN first, then the claim), host-pinned

Test `owner_pin_first_then_helpdesk_claim_leaves_the_old_pin_dead`: empty room, owner PIN 2468
first, then the locked help-desk file's rows land unretired. After the relaunch: 2468 opens the
room, the session is admin (`auth_state` reads no admin code, mode helpdesk), and 1357 is dead
everywhere — `verify_admin_pin(1357)` false, `verify_owner_pin(1357)` false. The real-app drive
of H4 stays open: planting mid-run is beyond the runner; the substance is pinned here.
