# mshta capture driver (issue #832)

Drives the official offline eBIRForms package in real Windows mshta through
a fixture's steps and captures the pre-encryption plaintext the official
`saveXML`/`saveXMLsubmit` write. Ships only with the network safety proven,
per issue #832.

## Network safety, exactly

The driver never changes any machine state: no hosts-file edits, no proxy
edits, and it never touches Windows Firewall profiles (per-program firewall
rules are worthless on these machines - the profiles are off). The machine
must already isolate the BIR hosts; the driver proves it before mshta ever
starts, in the same session, and refuses to run otherwise.

1. **Probe gate.** `run-capture.ps1` builds the instrumented copy, then runs
   `probe-network.ps1` against it and refuses to start unless the probe
   exits 0. The probe output is copied beside every capture. THE ORDER IS THE
   SAFETY: step A runs first and uses no network beyond resolution - the hosts
   file is read and each of the 14 names is resolved; if any answer is a
   routable address the probe fails there and never opens a single connection
   (proven by `probe-network.test.ps1` with a fake resolver returning a
   routable address: zero connect calls). Step B runs only after A passed, so
   its connect attempts can only hit the null route. The probe covers all 14
   BIR hosts the package names, through:
   - step A resolution (`Resolve-DnsName` - every host must resolve only to
     0.0.0.0/127.0.0.0/8/::1 or be unresolvable, with a working resolution
     control on example.com),
   - raw TCP (`Test-NetConnection` - every host unreachable on 443, 80, 21
     and 22, with a working raw-socket control on example.com:80),
   - both HTTP stacks mshta can use: WinINET (MSXML2.XMLHTTP, honours the
     WinINET proxy) and WinHTTP (MSXML2.ServerXMLHTTP, bypasses it), via the
     committed `probe-stacks.hta`; the control host must fail on WinINET
     (proving the dead proxy) and succeed on WinHTTP (proving the probe
     itself works),
   - a sha256 hash check that none of the copy's upload binaries is the real
     one (hashes in `stubs/real-upload-binary-hashes.json`, recorded from the
     binaries as found on the capture machine before stubbing) plus a live
     stub run whose log line must appear with the password arguments masked.
   Any failure, or no output, fails closed. Committed literal outputs:
   `evidence/probe-output.txt` (passing), `evidence/negative-control.txt`.
2. **Negative control.** `negative-control.ps1` proves the probe can tell
   blocked from unblocked using only harmless hosts (never a BIR host, never
   a BIR block removed): example.org as-is (routable) makes the probe fail in
   step A with zero connect attempts, while example.org null-routed in the
   hosts file (restored in a `finally` block) passes - the probe does detect
   the block, not merely always-fail or always-pass. `probe-network.test.ps1`
   is the fake-resolver test: a routable answer means no connect call is ever
   made. Committed literal outputs: `evidence/probe-output.txt`,
   `evidence/negative-control.txt`, `evidence/probe-test.txt`.
   One honesty note: the real WinSCP.com hash is not recorded (only the .exe
   hashes were captured before stubbing); the recursive hash check therefore
   treats any real-binary match as fatal for the three recorded names and the
   copy-tree walk covers WinSCP.com presence.
3. **Upload stubs in the copy** (never the pristine package):
   `stubs/ebfSFTP.exe`, `stubs/cFTPSend.exe`, `stubs/WinSCP.exe`, `stubs/WinSCP.com` are log-only
   binaries (source: `stubs/upload-stub.cs`) that append a line - time, the
   arguments with everything from the username position onward masked per the
   real signatures (`ebfSFTP.exe host port username password folder sendName`;
   `cFTPSend.exe folder sendName mode host sslport port username password`) -
   and exit non-zero. In the copied `js/eBIRTools.vbs`, both
   `RenameAndSendFile` and `RenameAndSendFile_original` are replaced with a
   log-only stub. In the page, `driver.js` replaces `RenameAndSendFile`,
   `XMLHttpRequest` and the HTTP `ActiveXObject` classes, installed at load
   time before any step and asserted by a self-test: if the stubs are not
   live, the driver writes SELFTEST-FAIL and runs no step. The replacements
   are logged no-ops for http(s) URLs only; the forms' own local data-file
   loads (rdo.xml, the tosa data - never http(s)) pass through to the real
   object, since a file-local fetch cannot reach the network and the probe
   plus the hosts null-routes backstop everything regardless.
4. **Steps never submit.** The step list types into fields and waits only;
   `saveXML`/`saveXMLsubmit`/`saveEncryptedProfile` are local save+encrypt
   calls (verified in the official source: no network token in either body).
   The online submit buttons are never pressed. Only dummy fixture data is
   ever typed.
5. **Evidence beside every capture.** The output directory of each run holds
   `probe-output.txt` (the probe that gated this very run), `driver.log`,
   `dialog-watcher.log` (every auto-dismissed script-error dialog), the
   captured plaintexts, and `result.json` (validation-succeeded flag, dialog
   count, per-step errors).

## Usage

```
powershell -ExecutionPolicy Bypass -File run-capture.ps1 `
  -HtaPath <package>orms\BIR-Form0605.hta `
  -StepsJson .\steps-0605.json `
  -OutputDir <out>
```

`-WorkDir` must be a folder under the tool's own directory; a non-empty
folder the driver did not create is refused. The machine must first be
isolated: every BIR host null-routed to 0.0.0.0 in the hosts file and the
user's WinINET proxy on a dead port - the probe verifies both and the driver
will not set them up for you.
