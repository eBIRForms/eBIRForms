driver: gpui-agent-cli 0.5.0

# PR 674 iPhone input regression: fix attempt and redirection evidence

## Exact inputs

| side | app | sibling nsh | nsh-gpui-agent pin in the app | result |
|---|---|---|---|---|
| BEFORE | `608d51bfe19336607e4469a70df2a3c7b1f07436` | `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` | `b0c1a5f2e0a23d9b37a8c3059fac52c0c9feae0b` | paste `500.` + type `25` reads `500.25` |
| AFTER | `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4` | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` | `db0e4ac6127078a05751149f0ec6bed68204f911` | same steps read `52500.` |
| candidate green run | `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4` | `7d29a777adc00ce6a1b57fc4b475f96bc699d6da` | `db0e4ac6127078a05751149f0ec6bed68204f911` | same failure, `52500.` |

The candidate nsh branch was local-only `fix/ios-input-selection-sync`: test commit `f5b329d1c` plus candidate `7d29a777a` (`ios: Report the synchronized input focus`). It was not pushed because the iPhone proof stayed red and the evidence shows the defect is outside hexuria/nsh.

## Red and candidate-green runs

- `before/report.md` and `before/amount-caret/`: the original green BEFORE proof.
- `after/report.md` and `after/amount-caret/`: the original red AFTER proof.
- `green/report.md` and `green/amount-caret/`: the candidate nsh branch on iPhone 17 Pro, iOS 26.5. The surrounding recipes still pass; amount-caret fails in the same way at s6.
- `green/nsh-diag.log`: file-based native diagnostic from a repeat run with temporary, uncommitted logging.

## Decisive diagnosis

The amount field's native edit sequence in `green/nsh-diag.log` is:

```text
input 4160 focused true
input 4160 changed "500."
input 4160 changed "2500."
input 4160 changed "52500."
input 4160 focused false
```

There is no `select` or `set_text` entry for input 4160 between paste and typing. Thus neither a counted selection write nor a controlled-value rewrite moves the caret. The first typed `2` is inserted at offset 0 (`2500.`) and the second at offset 1 (`52500.`), exactly what a second tap in the wide right-aligned field does.

The same diagnostic has zero `agent focused` entries. That is the key pin regression: the AFTER app's `nsh-gpui-agent` pin `db0e4ac` does not forward `Native::focused` from its iOS `StrictNative` wrapper, so every paste/type operation presses the input again even when it is already focused. The BEFORE app's newer pin `b0c1a5f` does forward focus (`focus_known` is true), so typing into the already-focused input does not retap it. Commit `1472e73` in hexuria/nsh-gpui-agent (`actions: A type's keys wait until its press provably focused the input`) and commit `b5e8172` (`web, ios: The web drivers say they know the focus...`) are later than `db0e4ac` and are included in `b0c1a5f`.

The counted-selection path is not implicated by this evidence. In the instrumented TIN field, counted `set_text`/`select` writes carried matching counts and behaved as designed. In the amount field there were no such writes at all.

## Consequence

A correct fix cannot be made solely in hexuria/nsh for this gpui-agent proof path: the missing dynamic-dispatch forwarding method is in hexuria/nsh-gpui-agent's iOS wrapper at pinned rev `db0e4ac`. The minimal repair is to use a plug rev containing the focus forwarding (for example `b0c1a5f`) or backport that focus forwarding to the plug rev line used by PR 674, then rerun this same iPhone suite.

All app runs used the scratch database and `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; app.info reported database `test`. No Queue, Send or Submit was pressed.

## Pin-fix proof (`kit/pin-buwiz-next` head `7debef50f`)

`pin-fix/` is the same iPhone 17 Pro/iOS 26.5 `674-iphone` suite after changing only the app's nsh-gpui-agent pin from `db0e4ac6127078a05751149f0ec6bed68204f911` to `b0c1a5f2e0a23d9b37a8c3059fac52c0c9feae0b` (with the matching lock entries). The app was built from commit `7debef50f`; the sibling nsh was `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` plus temporary diagnostic logging only.

Result: 7 pass, 0 fail. `amount-caret` passes: paste `500.` then type `25` reads `500.25`; the second amount flow reaches formatted `1,234.56`. `pin-fix/report.md` has the suite matrix and `pin-fix/amount-caret/` has the screenshots/receipt.

`pin-fix/nsh-diag.log` shows the repaired ordering directly. For input 4160:

```text
input 4160 focused true
agent focused Some(4160)
input 4160 changed "500."
agent focused Some(4160)
input 4160 changed "500.2"
agent focused Some(4160)
input 4160 changed "500.25"
```

There are no amount-field counted `select` or controlled `set_text` writes between paste and typing. The TIN mask still emits counted `set_text`/`select` pairs with matching counts, and the final blur formats `1234.56` to `1,234.56` as before.
