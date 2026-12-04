# #1078 iPhone narrow-selector proof

Mock-account iPhone simulator proof for the last desktop-only iOS selector rows.
The app ran with `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, and `BIR_SFTP_DRY_RUN=1`; no `--allow-send` was used.

| suite | run 1 | run 2 |
| --- | --- | --- |
| `nsh530-one-account-a` | 2/2 pass | 2/2 pass |
| `nsh530-one-account-b` | 2/2 pass | 2/2 pass |
| `owner-return-handoff` | 9/9 pass | 9/9 pass |

The images show the narrow account menu owner-proof fallback for accounts A and B and the owner-return first-PIN landing on the owner's frame. Redacted receipts and reports are beside them; recordings are linked from the pull-request evidence comment and are not tracked on `main`.
