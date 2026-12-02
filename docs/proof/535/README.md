# #535 biometric availability proof

- `macos-touchid-availability.txt`: LocalAuthentication reports Touch ID hardware but no enrolled biometry on this Mac. Enrollment is forbidden by the test constraints, so the Touch ID prompt could not be reached; the missing macOS biometric row is correct for this machine, not proven as a product bug.

The enable/unlock prompt reasons in the implementation are generic (`Turn on biometric unlock for eBIRForms`, `Unlock eBIRForms`) and contain no account or TIN.
