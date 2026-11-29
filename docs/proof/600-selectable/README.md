# PR 600 selectable Logs proof

**Result: YES — multi-line selection and copy work.**

- App head tested: `79b41fe0ef93810784674c9e373e231285b1d588`
- PR branch: `fix/logs-text-selection`
- NSH pin used: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- NSH checkout matched that commit; CLI line: `nsh 0.6.1 (8c78cfd)`
- gpui-agent CLI: `gpui-agent-cli 0.5.0`
- Rust: `cargo 1.99.0 (5f94df478 2026-08-27)`

The PR adds `selectable` to the Logs container and `select-text` to each log line in `nsh/screens/settings/Logs.tsx`. The pinned NSH kit contains the selectable view/text support used by those properties.

## Runtime proof

The real macOS development host was run from the app head above against a scratch database with:

```sh
BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 \
just nsh-run-agent macos <scratch-database>
```

No Queue, Send, Submit, or filing action was invoked. `BIR_SFTP_LIVE` was never set.

Settings → Logs showed `ebirforms.2026-11-29.log · 34 lines`. A native mouse drag selected across three visible log lines. The highlight remained visible while the mouse button was held:

![Drag-held multi-line selection](drag-held-selection.png)

After Cmd+C, the clipboard contained exactly the newline-separated text in `copied-log-selection.txt`:

```text
2026-11-29T02:59:46.699825Z  INFO nsh_app_ebirforms::door: eBIRForms started
2026-11-29T02:59:46.709523Z  INFO bir_core::db::migrations: Applying database migration v1
2026-11-29T02:59:46.711267Z  INFO bir_core::db::migration
```

`newline-evidence.log` records `newline_count: 2` and `splitlines: 3`.

Selection remained visible after copy:

![Selection after copy](selection-after-copy.png)

Regression check: mouse-wheel scrolling still revealed lower log lines after the container became selectable.

![Scrolled Logs regression](logs-scrolled-regression.png)

## Video

`selectable-logs-test.mp4` records the same run and selection attempt. The demo profile area and the transient setup secret are redacted in the committed copy.

## Caveat

The development host build completed with one warning whose detail was not inspected; it did not block the runtime test.
