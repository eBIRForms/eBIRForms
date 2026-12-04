# retire-in-core: the macOS matrix

The driven rows of #1079's rule on the real macOS app, mock accounts, no auth bypass,
the help-desk locked fixture (invented administrator PIN 1357, recovery key, authenticator
where a row says so; the 100 MB padded fixture for the move rows). gpui-agent recipes,
each row's screenshots beside it. No hash values anywhere; the recovery key is never
readable in any pushed picture.

## Kill rows — recovery-key claim, kill -9 mid-move, relaunch

| moment | kill at | relaunch showed |
|---|---|---|
| early in the copy | room 36.6 MB | the unlock page again; the key retyped ends at Set a PIN (kill-early/) |
| late in the copy | room 99.5 MB | the unlock page again; the key retyped ends at Set a PIN (kill-late/) |
| right after the file appears | copy-complete instant | straight to Set a PIN (kill-appeared/) |
| during the finish | copy complete, stable | straight to Set a PIN (kill-finish/) |
| after Home would show | legacy file gone, room 210 MB | straight to Set a PIN (kill-postfinish/) |

Never the old-PIN page, never a PIN-less Home, in any row.

## Sign-out during the move

Not driven in the real app on this machine: the pinned agent layer refuses the scratch
invoke that calls the production sign-out path ("invoke `app.sign_out` is unsupported"
while the schema-registered invokes answer in the same runs); the blocking claim page
replaces the window's whole content including its menu row (`menu-eBIRForms` is
target_gone mid-claim), so no sign-out surface exists in the window's semantic tree
while the move runs; and the macOS menu bar is not reachable from this harness (the
agent windows never become frontmost and System Events exposes no menu bar for the
process). The behaviour is proven by the core tests on the pushed commits:
`a_claim_whose_session_died_mid_move_still_retires_the_untyped_credentials` (the same
account signs back in: resume, Set a PIN) and
`second_account_mid_claim_moves_nothing_into_the_first_room` (a different account gets
its own empty room, nothing of the first's), both in
`crates/bir-core/src/legacy_claim/tests.rs`.

## The other rows

- **PIN claim killed after the link**: the typed PIN opens the app after the relaunch (pinkill/).
- **Authenticator-only fixture opened by the authenticator**: Set a PIN next, no second
  authenticator question; the relaunch before choosing shows the same (totp/).
- **PIN + authenticator fixture opened by the PIN**: Home at once; after the relaunch the
  PIN opens and nothing anywhere asks for an authenticator code (pintotp/).

## Harness notes, honestly

- The relaunch in these recipes is the runner's stop and start of the app (the macOS menu
  keybinding cannot be dispatched in this harness).
- The sign-out rows drive sign-out through a scratch-only agent invoke that calls the
  production sign-out path; the harness cannot reach the macOS menu. The invoke exists
  only in the proof checkout, never committed to a branch of the app.
- The fixture padding, the planted legacy credentials and the totp typing are the runner's
  scratch patches of the proof checkout, likewise never committed.
- The runner's post-relaunch device proof reports noise on pages before the owner PIN
  exists; the rows above read the driven steps themselves.
