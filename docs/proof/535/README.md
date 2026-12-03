# #535 proof: the lock page falls back to the PIN when the machine has no biometrics

Machine proof on macOS (this Mac has no Touch ID): the `lock-no-biometric` e2e suite signs in
through the local mock account server, sets the owner PIN, locks the app from the account menu and
asserts on the lock page:

- `owner-lock-pin` is visible: the PIN is the way back in;
- `lock-biometric` is absent: no biometric button or offer appears on a machine without biometrics.

Sign-in also passes straight from Set PIN to the first-run setup with no biometric offer page in
between (the sign-in recipe's own steps prove it: the offer, when biometrics exist, would interrupt
that path).

Proof runs need the in-flight accounts/lock fixes (plain main cannot complete a planted sign-in:
#873, #884, #881). The green run was on the batch tree `3d67b90e` + `fix/884-agent-bootstrap` +
`fix/881-device-store-first-open` merged locally; the recipes themselves are test files only and
ride plain main.
