# #530 lock page and Forgot PIN fallback proof

Mock-account macOS run only; the account is `account-a@example.com` and the owner PIN is the runner-owned invented fixture. No production account server, relay, BIR service, real taxpayer, real password, or real PIN was used.

The run was driven on a local merge of `origin/main` `871bdf34`, `accounts/apple-device-proofs` `58c84829`, and `fix/884-agent-bootstrap` `d4b55dc1` because main still had the known blank-after-Set-PIN bug that #873 fixes. Only the recipes and this proof folder are proposed for main here.

- `report.md` / `report.json`: two recipes passed.
- `lock-page-before-forgot.png`: the owner lock page names only the masked account and shows the PIN boxes, **Forgot PIN?**, and **Not you? Sign out**.
- `lock-page-after-forgot.png`: after **Forgot PIN?**, the current pre-server fallback says plainly: “PIN reset is not available yet. Try again later.”
- `sign-in-receipt.json` and `lock-forgot-receipt.json`: the gpui-agent step receipts; sign-in code and owner-PIN fixture values are redacted by the runner.

The GIF and full MP4 for the pull request live on the PR's never-merge `proof-media/<PR>` branch, not in main.
