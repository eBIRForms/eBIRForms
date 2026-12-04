# Windows real-app proof media for the next batch

Ordered local proof tree, not pushed as source: main `df7f5c38f702739373df2a0d16d59ba22f5524ed` + PR 1072 `8408093d0a1c9c98c79521205d55fedafca6f771` + PR 909 `ae9f54920480f60dae2d03c8a9f91416df92d619` + PR 1120 `b52efc73d51841645336cc4bab1d6ee132e6a8f6`; final merge commit `b0c16367e201a629cd9f592bbf4c6e6acabc2207`.

gpui-agent, mock accounts without the auth bypass, dry-run/test environment. The two 527 suites are the `--allow-send` controlled mock-relay runs. `lock-forgot-mock` and `windows-hello-no-hardware` reports preserve the stale pre-#1120 recipe failures for comparison.

`evidence/recipe-fix-windows/` contains the three Windows runs of each recipe-fixed suite on the ordered merged proof tree with scratch commit `781c2b868f2bf0846b2d2faeafe35ff8cb4d8b7e` applied.

`evidence/pin-reset-expired-windows/` contains the Windows expired-code attack row on the ordered merged proof tree. The mock reset-code life is 600 seconds; the runner waited 610 seconds before submitting the original code.
