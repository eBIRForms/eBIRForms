# #1038 locked legacy migration proof

macOS, mock accounts, dry-run transport, app commit `ca5bbf34`, pinned NSH 0.6.1 (`88cc9f2`). The planted fixture is the locked help-desk legacy fixture: old administrator PIN `1357`; a client taxpayer PIN is present but is not an owner credential.

- Driver suite `legacy-unlock-one-pin --accounts mock`: 2/2 pass.
- `legacy-unlock-sign-in`: pass, 2,148 ms.
- `legacy-unlock-one-pin`: pass, 1,319 ms.
- `legacy-unlock-pin.png`: the PIN-locked legacy page before the answer.
- `legacy-unlock-frame.png`: the same launch in the frame after exactly one correct old PIN, with `Restored 4 items` shown.
- Full media: `proof-media/1040` (`media/legacy-unlock-flow.gif`, `media/legacy-unlock-flow.mp4`).

PIN ownership after the move: in the locked help-desk shape the legacy administrator PIN typed at the unlock becomes the account-room owner PIN; client taxpayer PINs remain client-scoped and do not open the owner lock. This is proved by `after_a_helpdesk_move_the_admin_pin_is_the_owner_pin_and_client_pins_stay_client_scoped`.

The report and receipt beside this README have machine-local paths removed.
