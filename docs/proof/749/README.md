# Issue #749 relief-recipe evidence

Invented/demo data only. Every run used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1`, a runner-owned scratch database that the runner removed, dry-run mode only, and no production relay or live BIR.

Commands:

```sh
python3 scripts/e2e ios relief-2551q-suite --out <out>
python3 scripts/e2e macos relief-2551q-suite --out <out>
python3 scripts/e2e check relief-2551q-suite
```

## Result

Both runs passed all four suite entries on the branch working tree:

| target | setup-2551q | relief-2551q | nav-filings-after-special-print | relief-2551q-treaty |
|---|---|---|---|---|
| iPhone 17 Pro Simulator | pass | pass | pass | pass |
| macOS desktop | pass | pass | pass | pass |

`ios-print-preview.png` is the native iOS print sheet waited for by the phone recipe. `macos-print-window.png` is the unchanged desktop preview window. The `*-steps.json` files are the gpui-agent step receipts for each suite entry.

The treaty receipt shows the required clearing order: a relief is picked (`pick-treaty-before-no` / `picked-treaty-before-no`), Item 12 is switched to No, then back to Yes, and `blank-before-treaty` verifies the empty `Choose…` state before Treaty is picked again.

Absolute machine home paths in copied text evidence were replaced with `$HOME`.
