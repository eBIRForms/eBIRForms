## Proof: the help-desk admin lock-out after upgrade, and the fix

**Before (main):** a person who upgrades a locked help-desk install signs in, opens the older
data with the old admin PIN, and reaches Home as the help-desk admin — once. After quitting and
relaunching, the owner PIN page comes first and the PIN opens it, but then the help-desk Sign in
page appears. The admin sign-in (TIN 000-000-000 with the same PIN) is refused:
"Wrong TIN or PIN. Try again." There is no way forward: no other control on that page reaches
Home, Settings or the taxpayers. The admin is locked out of their own room permanently, while
clients can still sign in.

![Before: the admin PIN is refused on the Sign-in page](helpdesk-admin-after-upgrade/h2-before-admin-refused.png)

**After (this change):** the same upgrade, quit, relaunch, owner PIN — the person lands directly
at Home as the help-desk admin; no Sign in page appears. Settings opens. With client sign-in
switched on, the lock page offers Client sign-in; a client signs in with its TIN and PIN and sees
only its own taxpayer, and the owner returns with the owner PIN.

![After: Home as the help desk admin](helpdesk-admin-after-upgrade/after-home-as-helpdesk-admin.png)

| step | before | after |
|---|---|---|
| upgrade, first session | Home as help-desk admin | Home as help-desk admin (unchanged) |
| quit, relaunch, owner PIN | help-desk Sign in page; admin PIN refused, no way forward | Home as help-desk admin, no Sign in page |
| Settings | unreachable | opens as admin |
| client sign-in (when switched on) | works, taxpayer scope only | works, taxpayer scope only (unchanged) |

Recording of the after-run: `helpdesk-admin-after-upgrade/fix-proof-recording.mp4` in
`proof-media/1070-first-claim` at `f10fc028c`.

**What the change is:** one derivation point. While a room has an owner PIN, `auth_state` reads
no legacy admin code (PIN or authenticator), exactly as it already did for solo rooms — because the
verify verbs already refuse those credentials while an owner PIN exists, the state the shell reads
now says they are gone. Rooms already upgraded with the broken build heal at their next unlock;
no migration and no rewrite of their data. Host-level red-first tests pin the end state and the
refusal of every legacy admin verb.
