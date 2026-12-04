# helpdesk-admin-after-upgrade — the lock-out on main and its fix, real-app proof

The upgraded help-desk lock-out, proven on exact main `403de437` (before) and the fix
`rehearse/helpdesk-admin-after-claim` head `5efbd4e3f` on batch tree `6c7d70121` (after).
macOS, gpui-agent recipes, mock accounts, no auth bypass.

## Before (main 403de437)
- `h1-home-as-admin-first-session.png` — the upgrade itself works: first session ends at Home as Help desk admin.
- `h2-before-admin-refused.png` — THE LOCK-OUT: quit, relaunch, owner PIN page, 1357 → the help-desk Sign in
  page; TIN 000-000-000 + PIN 1357 refused: "Wrong TIN or PIN. Try again." No way forward: `auth-open` absent,
  `frame` absent.
- `h2b-client-signin-works.png` — a fixture client (123456788/2222) CAN sign in (taxpayer scope only); the
  lock-out is specific to the admin role.

## After (fix, 5efbd4e3f) — evidence macos-20261204-063915 and macos-20261204-064233, all steps green
- `after-owner-page-first.png` — relaunch: the owner PIN page first, as before.
- `after-home-as-helpdesk-admin.png` — THE FIX: 1357 → Home directly, sidebar "Help desk admin / TIN 000-000-000",
  no Sign in page anywhere (asserted absent).
- `after-settings-security.png` — Settings opens as admin (Account page, Help desk admin profile).
- `after-handoff-enabled.png` — Client sign-in switched on in Settings with the owner PIN.
- `after-lock-page.png` — locked: the owner lock page offers Client sign-in.
- `after-client-scoped-home.png` — the client (123456788/2222) signs in, scoped to its own taxpayer only.
- `fix-proof-recording.mp4` — screen recording of both runs.
- `fix-proof-report.md`, `handoff-chain-report.md` — runner reports.
