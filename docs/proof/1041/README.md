# #1041 Forgot PIN unavailable-proof note proof

Mock-account Windows run only; the account and taxpayer are invented fixtures and the owner PIN is the runner-owned invented fixture. No production account server, relay, BIR service, real taxpayer, real password, or real PIN was used.

The before image comes from the same application tree at the pre-fix head used for the #1013 Windows drive. The after run is the pull request head on the Windows no-hardware stand-in (`EBIR_TEST_OS_LOGIN=1`), where Windows answers that no Windows Hello owner proof is available.

- `before-windows-no-note.png`: after **Forgot PIN?**, the lock page used to say nothing.
- `after-windows-note.png`: after **Forgot PIN?**, the lock page says plainly: “PIN reset is not available yet. Try again later.”
- `before-receipt.json` and `after-receipt.json`: the gpui-agent step receipts; sign-in code and owner-PIN fixture values are redacted by the runner.
- `report.md` / `report.json`: the no-hardware suite result.

The GIF and full MP4 for the pull request live on the PR's never-merge `proof-media/<PR>` branch, not in main.
