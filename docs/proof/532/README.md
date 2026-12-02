# #532 client handoff proof

Mock-account mode only; invented account and PIN.

- `macos-client-handoff-enabled.png`: owner-PIN confirmation succeeded and the macOS client-handoff switch is on.
- `macos-client-signin-missing-on-lock.png`: after restart with the switch persisted on, the owner lock page still has no Client sign-in action. Runtime/database inspection showed the room setting remained `client_handoff=1`; this is a product bug, not an automation failure. Filed as #857 because the failing wiring belongs to the joined client-handoff/lock-page packages, not to this PR's Apple screen-lock hook.

## Final-head runtime check (a7a700a5, 2026-12-02)

At commit a7a700a5998da7bb13007f757e6662c59a13d963, owner-PIN confirmation enabled client handoff on the existing setup-complete scratch room (`client_handoff=1`), and the lock page then showed the Client sign-in action (`a7a700-client-signin-on-lock.png`). This does not reproduce the missing-action behavior tracked as issue #857. No taxpayer client PIN flow was attempted because the scratch room has no taxpayer profile. Receipt: `a7a700-client-handoff-receipt.json`.
