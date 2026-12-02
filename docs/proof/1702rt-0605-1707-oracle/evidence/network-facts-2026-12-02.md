# Network facts read from the machine 2026-12-02 (raw output)

All commands run on the capture machine after the stop order; nothing was
cleaned or changed before reading. mshta was not run for these facts.

## 1. hosts file (Get-Content ...\etc\hosts, non-comment lines)

```
10.0.2.15 host.docker.internal
10.0.2.15 gateway.docker.internal
127.0.0.1 kubernetes.docker.internal
172.16.255.1 git-manager.local
0.0.0.0 bir.brickftp.com
0.0.0.0 bir.gov.ph
0.0.0.0 birdata.ph
0.0.0.0 birgovph.com
0.0.0.0 birgovph.org
0.0.0.0 ebirforms.bir.gov.ph
0.0.0.0 ebirformsversion.ph
0.0.0.0 ebirformsversiontest.ph
0.0.0.0 efps-rearch.bir.gov.ph
0.0.0.0 efps.bir.gov.ph
0.0.0.0 smtp1.birgovph.org
0.0.0.0 ws1.birgovph.com
0.0.0.0 ws2.birgovph.com
0.0.0.0 www.bir.gov.ph
```

Package scan (197 text files of the official offline package) for
http/ftp/sftp/birgov/bir.gov hosts — every live BIR host is in the null-routed
list above. Not null-routed but proven dead artifacts: `220.5.13.161`,
`220.5.13.94` (only inside commented-out img/debug lines),
`www.birgovph.net` (commented out in js/string-util.js line 917),
`ws.client.ph.gov.bir.web` (a SOAP xmlns namespace string, not a fetched
host). No live unrouted host exists in the package.

## 2. Resolution and reachability now

`Resolve-DnsName` for bir.gov.ph, www.bir.gov.ph, birgovph.com,
ws1/ws2.birgovph.com, efps.bir.gov.ph, smtp1.birgovph.org, bir.brickftp.com
— every one resolves to `0.0.0.0`.

`Test-NetConnection` ports 443/80/21/22 on ws1.birgovph.com, efps.bir.gov.ph,
www.bir.gov.ph — every line `reachable=False`. The full 14-host raw-TCP sweep
(443 and 21) is committed as `rawtcp-14hosts.txt` — all `reachable=False`.

## 3. Which stacks are really blocked

- WinINET (MSXML2.XMLHTTP / native XMLHttpRequest inside mshta): blocked —
  proxy 127.0.0.1:9, and `Test-NetConnection 127.0.0.1 -Port 9` gives
  `reachable=False` (nothing listens).
- WinHTTP (ServerXMLHTTP/WinHttp) and raw sockets: NOT machine-blocked — they
  bypass the WinINET proxy entirely (probe shows `status=200` for
  example.com). Only the hosts null-routes constrain them machine-level,
  plus the in-page stubs inside harness copies.
- The official page's actual send path uses neither: `RenameAndSendFile`
  (js/eBIRTools.vbs) shells `cFTPSend.exe` with the server credentials —
  a raw-sockets binary. In the harness copy cFTPSend.exe, ebfSFTP.exe and
  WinSCP.exe are now log-only stub binaries (exit 1, arguments logged with
  credentials masked — see `cftpsend-stub.cs`, `cftpsend-stub.log`), and
  `RenameAndSendFile` in the copied eBIRTools.vbs is a log-only stub.

## 4. The driven calls in every run

Driver lines (make_mshta_fixture.py): `saveXML(false)`,
`saveXMLsubmit(true)`, `saveEncryptedProfile(true)`. Verified in the official
source 2026-12-02: the argument of `saveEncryptedProfile(isFromSubmit)`
(BIR-Form1702RTv2018C.hta line 9931) is a UI-prompt flag ("if undefined, use
default saving" — it selects whether the USB-export confirm appears), NOT a
send flag. The full body (6094 chars) contains no `sendEmail`, no
`RenameAndSendFile`, no `XMLHTTP`, no `WinHttp`, no SFTP token.
`saveXMLsubmit`'s body (12074 chars) likewise contains zero network tokens.
Neither validate-online nor any submit/upload call was ever invoked by the
driver in any run. The only transmission path in the package is
`RenameAndSendFile` (js/eBIRTools.vbs lines 29-32 and 85-90:
`objShell.Run("""cFTPSend.exe"" " & hostName & " " & port & " " & username &
" " & password ...`) called once from `sendEmail` (hta line 9266), which is
wired exclusively to the onclicks of `ebirOnlineConfirmSubmit` (line 4428)
and `ebirEnrollYes` (line 4453) — never pressed or invoked in any run.

## 5. Evidence nothing left the machine, per run group

- Dialog auto-dismissal logs (committed `dialog-watcher*.log`) contain no
  "Submit Success" / sent text.
- `Get-DnsClientCache | Where-Object Entry -match 'bir'` shows only 0.0.0.0
  entries — no pre-block real-IP resolution of any BIR host cached.
- No `blocked RenameAndSendFile` line exists in any capture log — it was
  never invoked (consistent with the wiring, not merely absent evidence).
- **Today's driven runs (2026-12-02): NOT SENT** — driven functions have no
  network call (quoted), hosts null-routes were in place, proxy dead, upload
  binaries stubbed partway through (inert regardless: never invoked).
- **The 77 captures (made 2026-11-30/12-01): not sent by the driven path
  (code analysis only); the machine block was NOT yet in place.** The hosts
  null-routes and dead-proxy block were put in place on 2026-12-01 after the
  firewall-profiles discovery; captures made before that date had only the
  inert firewall rule. No positive evidence of any transmission exists
  (no success dialog, no log, nothing in the driven path), but per the
  machine-block criterion those captures are NOT claimed as machine-blocked.
  Honesty caveat: cFTPSend.exe is a raw-sockets binary; had any untraced
  trigger run it against a hard-coded IP, nothing machine-level would have
  stopped it on either date — the two IPs in the package exist only in
  commented-out code, and no evidence of any such trigger exists.

## 6. Data the forms held

Only the repository's dummy fixtures — TINs 111222333000, 111222339000,
987654321000, 444555666 and similar fictitious test values; no real taxpayer
data was present in any run.

## 7. Probe state after this round (2026-12-02)

`probe-output.txt` (in this folder) is the literal output of the committed
`probe-full.hta`: control host reachable on WinHTTP (`status=200` — by
design), every one of the 14 BIR hosts FAIL on WinINET and WinHTTP, the
cFTPSend stub runs once and shows its log line (`cFTPSend-stub exit code=1`),
and `BATCH-VERDICT: upload binaries are stubs` (all three upload binaries in
the harness copy are 4 KB stubs; real-binary hashes recorded in
`real-upload-binary-hashes.json`).
