# #535 proof: Touch ID present, nothing enrolled: only the PIN shows

Machine proof on macOS, run with `EBIR_TEST_OS_LOGIN=1` so the app makes the real LocalAuthentication
probe. This Mac has Touch ID hardware present but no enrolled biometry. The `lock-no-biometric` e2e
suite signs in through the local mock account server, sets the owner PIN, locks the app from the
account menu and asserts on the lock page:

- `owner-lock-pin` is visible: the PIN is the way back in;
- `lock-biometric` is absent: no biometric button appears when nothing is enrolled;
- `biometric-offer-page` is absent: no offer page is left behind the lock page.

`macos-touchid-availability.txt`: LocalAuthentication reports Touch ID hardware but no enrolled biometry on this Mac. Enrollment is forbidden by the test constraints, so the Touch ID prompt could not be reached; the missing macOS biometric row is correct for this machine, not proven as a product bug.

The enable/unlock prompt reasons in the implementation are generic (`Turn on biometric unlock for eBIRForms`, `Unlock eBIRForms`) and contain no account or TIN.

The rerun passed 2/2 with `EBIR_TEST_OS_LOGIN=1` on this branch merged with `main`, plus
`fix/884-agent-bootstrap` and `fix/881-device-store-first-open` merged locally for the still-in-flight
first-sign-in fixes. The recipes themselves are test files only and ride plain main.
