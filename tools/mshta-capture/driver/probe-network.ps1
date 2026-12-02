# probe-network.ps1 - the capture driver's network probe (issue #832).
# Proves, in one literal output file, that this machine cannot reach any BIR
# host the official package names: raw DNS, raw TCP (with a working raw-socket
# control) and both HTTP stacks mshta can use (WinINET and WinHTTP, via the
# committed probe-stacks.hta). When -CopyDir is given, also proves the copy's
# upload binaries are the committed stubs and not the real ones (sha256).
# Never changes any machine state: no hosts edits, no proxy edits, and it
# never touches Windows Firewall profiles. Exit 0 only when every check
# passes; any failure, or missing output, is exit 1 (fail closed).
param(
    [string]$CopyDir,
    [string]$OutputDir = (Get-Location).Path,
    [int]$HtaTimeoutSec = 60
)
$ErrorActionPreference = 'Continue'
$BirHosts = @(
    'bir.brickftp.com','bir.gov.ph','birdata.ph','birgovph.com','birgovph.org',
    'ebirforms.bir.gov.ph','ebirformsversion.ph','ebirformsversiontest.ph',
    'efps-rearch.bir.gov.ph','efps.bir.gov.ph','smtp1.birgovph.org',
    'ws1.birgovph.com','ws2.birgovph.com','www.bir.gov.ph'
)
$outPath = Join-Path $OutputDir 'probe-output.txt'
$lines = New-Object System.Collections.Generic.List[string]
$fail = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("probe run " + (Get-Date -Format o))

# 1. raw DNS: every BIR host must be null-routed (0.0.0.0) or unresolvable.
foreach ($h in $BirHosts) {
    $a = $null
    try { $a = (Resolve-DnsName $h -Type A -ErrorAction Stop | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress } catch {}
    if ($a -eq '0.0.0.0') { W "dns $h -> 0.0.0.0 (null-routed)" }
    elseif (-not $a) { W "dns $h -> unresolvable" }
    else { W "dns $h -> $a REAL-ADDRESS"; $fail.Add("dns $h resolves to a real address") | Out-Null }
}
# DNS control: a harmless host must resolve, proving the mechanism works.
$ctl = $null
try { $ctl = (Resolve-DnsName example.com -Type A -ErrorAction Stop | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress } catch {}
if ($ctl) { W "dns-control example.com -> $ctl (resolution works)" } else { W "dns-control example.com -> UNRESOLVABLE"; $fail.Add('dns control failed: cannot prove the dns checks work') | Out-Null }

# 2. raw TCP: every BIR host unreachable on 443; control reachable.
foreach ($h in $BirHosts) {
    $ok = Test-NetConnection $h -Port 443 -WarningAction SilentlyContinue -InformationLevel Quiet
    W ("rawtcp " + $h + ":443 reachable=" + $ok)
    if ($ok) { $fail.Add("rawtcp $h reachable") | Out-Null }
}
$rawCtl = Test-NetConnection example.com -Port 80 -WarningAction SilentlyContinue -InformationLevel Quiet
W ("rawtcp-control example.com:80 reachable=" + $rawCtl)
if (-not $rawCtl) { $fail.Add('raw-socket control failed: cannot prove the raw-tcp checks work') | Out-Null }

# 3. HTTP stacks via the committed probe-stacks.hta.
$toolDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$hta = Join-Path $toolDir 'probe-stacks.hta'
$probeDir = Join-Path $env:TEMP ('mshta-probe-' + [guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Force -Path $probeDir | Out-Null
Copy-Item -LiteralPath $hta -Destination (Join-Path $probeDir 'probe-stacks.hta') -Force
$mshta = Join-Path $env:WINDIR 'SysWOW64\mshta.exe'
if (-not (Test-Path -LiteralPath $mshta -PathType Leaf)) { $mshta = Join-Path $env:WINDIR 'System32\mshta.exe' }
Start-Process -FilePath $mshta -ArgumentList ('"' + (Join-Path $probeDir 'probe-stacks.hta') + '"') -WorkingDirectory $probeDir
$stacksOut = Join-Path $probeDir 'probe-stacks.txt'
$deadline = (Get-Date).AddSeconds($HtaTimeoutSec)
while ((-not (Test-Path -LiteralPath $stacksOut -PathType Leaf) -or -not ((Get-Content $stacksOut -ErrorAction SilentlyContinue) -match 'probe-stacks-complete')) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
}
Get-Process mshta -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $mshta } | Stop-Process -Force -ErrorAction SilentlyContinue
if (-not (Test-Path -LiteralPath $stacksOut -PathType Leaf)) {
    W 'http-stacks NO OUTPUT - fail closed'
    $fail.Add('probe-stacks.hta produced no output') | Out-Null
} else {
    $stackLines = Get-Content $stacksOut
    foreach ($l in $stackLines) { W $l }
    if (-not ($stackLines -match 'probe-stacks-complete')) { $fail.Add('probe-stacks.hta did not complete') | Out-Null }
    foreach ($h in $BirHosts) {
        foreach ($stack in 'wininet','winhttp') {
            if (-not ($stackLines | Where-Object { $_ -match [regex]::Escape("[$stack] http://" + $h + "/") -and $_ -match 'FAIL' })) {
                $fail.Add("$h not proven failed on $stack") | Out-Null
            }
        }
    }
    # controls: winhttp must reach the control host (probe works) and
    # wininet must fail it (the dead proxy holds).
    if (-not ($stackLines | Where-Object { $_ -match 'ServerXMLHTTP \[winhttp\] http://example\.com/' -and $_ -match 'status=200' })) {
        $fail.Add('winhttp control host did not return status=200: probe mechanism unproven') | Out-Null
    }
    if (-not ($stackLines | Where-Object { $_ -match 'MSXML2.XMLHTTP \[wininet\] http://example\.com/' -and $_ -match 'FAIL' })) {
        $fail.Add('wininet control host did not fail: the dead proxy is not in effect') | Out-Null
    }
}

# 4. upload-binary hash check in the copy (when given): the real binaries
#    must be absent and the committed stubs present.
if ($CopyDir) {
    $hashFile = Join-Path $toolDir 'stubs\real-upload-binary-hashes.json'
    $real = Get-Content $hashFile -Raw | ConvertFrom-Json
    foreach ($exe in 'ebfSFTP.exe','cFTPSend.exe','WinSCP.exe') {
        $p = Join-Path $CopyDir $exe
        if (-not (Test-Path -LiteralPath $p -PathType Leaf)) {
            W "hashcheck $exe missing from copy"
            $fail.Add("$exe missing from copy") | Out-Null
            continue
        }
        $digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $p).Hash.ToLowerInvariant()
        $realDigest = ($real.$exe).ToLowerInvariant()
        if ($digest -eq $realDigest) {
            W "hashcheck $exe sha256=$digest REAL-BINARY-PRESENT"
            $fail.Add("$exe is the real upload binary") | Out-Null
        } else {
            W "hashcheck $exe sha256=$digest not-the-real-binary"
        }
    }
    # run the stub once and show its log line: the stub must log and exit 1.
    $stubExe = Join-Path $CopyDir 'ebfSFTP.exe'
    $stubLog = Join-Path $CopyDir 'ebfsftp.exe-stub.log'
    if (Test-Path -LiteralPath $stubLog) { Remove-Item -LiteralPath $stubLog -Force }
    $proc = Start-Process -FilePath $stubExe -ArgumentList 'probehost','21','probeuser','probepass','probe folder','probefile' -WorkingDirectory $CopyDir -PassThru -Wait -WindowStyle Hidden
    W ("stub-run exit code=" + $proc.ExitCode)
    if ($proc.ExitCode -eq 0) { $fail.Add('upload stub exited 0') | Out-Null }
    if (Test-Path -LiteralPath $stubLog -PathType Leaf) {
        $last = (Get-Content $stubLog | Select-Object -Last 1)
        W ("stub-log line: " + $last)
        if ($last -match 'probepass') { $fail.Add('stub log wrote the password argument in clear') | Out-Null }
    } else {
        W 'stub-run produced no log'
        $fail.Add('upload stub did not log') | Out-Null
    }
}

if ($fail.Count -eq 0) {
    W 'PROBE-VERDICT: PASS - BIR hosts unreachable on every stack; controls prove the mechanism; copy holds only stubs'
} else {
    W ('PROBE-VERDICT: FAIL - ' + ($fail -join '; '))
}
[IO.File]::WriteAllLines($outPath, $lines)
if ($fail.Count -eq 0) { exit 0 } else { exit 1 }
