# #532 client handoff proof

Mock-account mode only; invented account and PIN.

- `macos-client-handoff-enabled.png`: owner-PIN confirmation succeeded and the macOS client-handoff switch is on.
- `macos-client-signin-missing-on-lock.png`: after restart with the switch persisted on, the owner lock page still has no Client sign-in action. Runtime/database inspection showed the room setting remained `client_handoff=1`; this is a product bug, not an automation failure. Filed as #857 because the failing wiring belongs to the joined client-handoff/lock-page packages, not to this PR's Apple screen-lock hook.
