# mshta capture driver

**Network safety first: this driver never contacts the BIR, any relay, or
any network host.** `run-capture.ps1` refuses to start unless an enabled
outbound-block Windows Firewall rule exists for BOTH
`System32\mshta.exe` and `SysWOW64\mshta.exe` (it prints the verified
rule names). `driver.js` stubs the upload helper (`RenameAndSendFile`),
`XMLHttpRequest`, and every HTTP ActiveX object to logged no-ops, and the
step files never call the online submit path (`saveXMLsubmit`). The
official package is used strictly offline.

This directory contains a repeatable capture harness for official eBIRForms HTAs. It drives a copied form in `mshta.exe`; the official package is not included and must be obtained separately from the BIR.

## Inputs

- `-HtaPath`: the form HTA inside the official package's extracted runtime, normally `<extracted-root>\forms\BIR-Form<name>.hta`. The sibling `js`, `jq`, `xml`, `css`, and `img` directories are required.
- `-StepsJson`: an ordered JSON array. Supported steps are exactly:
  - `{"set":"element-id","value":"text"}`
  - `{"click":"element-id"}`
  - `{"call":"pageFunction()"}`
  - `{"wait":500}`
- `-OutputDir`: folder that receives the plaintext capture.
- `-WorkDir`: optional sandbox folder. It is deleted and recreated by the runner.
- `-EncryptExe`: optional official `Encrypt.exe`. If present it is copied only into the sandbox so the normal staging behavior is preserved. It is never part of the deliverable.

`steps-0605.json` is the validated fictitious-data fixture for form 0605.

## Usage

From this directory on Windows:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\run-capture.ps1 `
  -HtaPath 'C:\path\to\extracted-package\forms\BIR-Form0605.hta' `
  -StepsJson .\steps-0605.json `
  -OutputDir C:\path\to\capture-output `
  -WorkDir C:\path\to\capture-work `
  -EncryptExe 'C:\path\to\official-install\Encrypt.exe' `
  -TimeoutSec 120
```

`-EncryptExe` may be omitted; the pre-encryption plaintext is still captured before the external encryption invocation in the copied runtime.

## What the runner does

1. Verifies the HTA, steps JSON, driver, and official runtime asset directories exist.
2. Copies the form and runtime assets into the sandbox; it does not alter the official extracted package.
3. Injects `driver.js` into the copied HTA and instruments the copied `js\eBIRTools.vbs` so the file handed to `EncryptFile` is copied first as `pre-encryption-<staged-name>.xml`.
4. Starts `mshta.exe` with the sandbox as its working directory.
5. For a `set` step it locates the element by id, logs its type/disabled/readonly state, assigns `.value` directly, then fires `keyup`, `change`, and `blur` in that order, logging the value after each event.
6. For a `click` step it clicks the element by id. For a `call` step it evaluates the named page call. For a `wait` step it waits the requested milliseconds.
7. Captures alert/confirm/prompt/modal dialog text without opening a blocking dialog.
8. Copies harness-captured ordinary savefile plaintext, submit plaintext, final savefile plaintext, pre-encryption plaintext, dialog texts, `driver.log`, `vbs-capture.log`, and `result.json` into `OutputDir`.

The harness blocks `window.open`. It does not press `Submit`, `Send`, or `Upload`, does not invoke `sendEmail`, and does not upload anything. The included fixture invokes only `validate()`, `saveXML(false)`, `saveXMLsubmit(true)`, and `saveEncryptedProfile()`; `saveXMLsubmit(true)` is used solely to capture the plaintext the submit path stages locally.

## 0605 evidence

`evidence-0605/` was produced with the official eBIRForms package v7.9.6.2.1 extracted runtime and fictitious values only. Its pre-encryption plaintext contains 240 records, with `AtcCode1` through `AtcCode144` and `TaxTypeCode1` through `TaxTypeCode40` immediately before `txtFinalFlag`. Validation succeeded with the exact dialog text in `dialog-1-alert.txt`.

Machine-specific pieces still required at runtime: Windows `mshta.exe`, the official extracted eBIRForms runtime, and optionally the official `Encrypt.exe`. They are inputs, not files in this repository.
