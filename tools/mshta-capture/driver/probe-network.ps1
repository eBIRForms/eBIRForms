# probe-network.ps1 - the capture driver's network probe (issue #832).
# ORDER IS THE SAFETY: STEP A uses no network at all beyond name resolution
# - the hosts file is read and every probed name is resolved, and every
# answer must be a null route (0.0.0.0, 127.0.0.0/8 or ::1). If any name
# resolves to a routable address the probe FAILS HERE and never opens a
# single connection. STEP B runs only after A passed: the connect/GET
# attempts, which can then only hit the null route, to show each stack
# fails. Never changes any machine state; never touches Windows Firewall
# profiles. Exit 0 only when every check passes (fail closed).
#
# -Hosts overrides the probed names (the negative control uses it with a
# harmless host - never a BIR host). -DnsResultsFile is the fake-resolver
# test hook: when given, resolutions are read from that JSON file instead
# of the resolver, so the test can prove that a routable answer means no
# connect call is ever made.
param(
    [string]$CopyDir,
    [string]$OutputDir = (Get-Location).Path,
    [int]$HtaTimeoutSec = 60,
    [string[]]$Hosts,
    [string]$DnsResultsFile
)
$ErrorActionPreference = 'Continue'
if (-not $Hosts) {
    $Hosts = @(
        'bir.brickftp.com','bir.gov.ph','birdata.ph','birgovph.com','birgovph.org',
        'ebirforms.bir.gov.ph','ebirformsversion.ph','ebirformsversiontest.ph',
        'efps-rearch.bir.gov.ph','efps.bir.gov.ph','smtp1.birgovph.org',
        'ws1.birgovph.com','ws2.birgovph.com','www.bir.gov.ph'
    )
}
$outPath = Join-Path $OutputDir 'probe-output.txt'
$lines = New-Object System.Collections.Generic.List[string]
$fail = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("probe run " + (Get-Date -Format o))

function Test-IsNullRoute([string]$addr) {
    if (-not $addr) { return $false }
    if ($addr -eq '0.0.0.0' -or $addr -eq '::1' -or $addr -eq '::') { return $true }
    if ($addr -match '^127\.') { return $true }
    return $false
}

# STEP A - no connections at all. Read the hosts file, then resolve every
# name; a routable answer for ANY probed host ends the probe before one
# packet is sent.
$hostsFile = Join-Path $env:WINDIR 'System32\drivers\etc\hosts'
$hostsText = [IO.File]::ReadAllText($hostsFile)
$hostsLines = ($hostsText -split "`r?`n") | Where-Object { $_ -notmatch '^\s*(#|$)' }
W ("hosts-file non-comment lines: " + $hostsLines.Count)

$fake = $null
if ($DnsResultsFile) {
    $script:fake = Get-Content $DnsResultsFile -Raw | ConvertFrom-Json
    W "resolver: FAKE results from $DnsResultsFile (test hook)"
} else {
    W 'resolver: system'
}
# Resolve EVERY address the resolver returns, for BOTH families (A and
# AAAA): a name with a routable IPv6-only answer must not pass step A.
# Returns a list of address strings; empty means unresolvable. The fake hook
# accepts a string or an array of strings per host.
function Resolve-ProbeHost([string]$name) {
    $answers = New-Object System.Collections.Generic.List[string]
    if ($script:fake) {
        $entry = $script:fake.$name
        if ($null -eq $entry) { return $answers }
        if ($entry -is [array]) { foreach ($e in $entry) { $answers.Add([string]$e) } } else { $answers.Add([string]$entry) }
        return $answers
    }
    foreach ($type in @('A','AAAA')) {
        try {
            foreach ($r in (Resolve-DnsName $name -Type $type -ErrorAction Stop | Where-Object Type -eq $type)) {
                $answers.Add([string]$r.IPAddress)
            }
        } catch {}
    }
    return $answers
}

$stepAFailed = $false
foreach ($h in $Hosts) {
    $inHosts = ($hostsLines | Where-Object { $_ -match ('(0\.0\.0\.0|127\.\d+\.\d+\.\d+\.\d+|::1)\s+' + [regex]::Escape($h) + '(\s|$)') }).Count -gt 0
    $addrs = Resolve-ProbeHost $h
    if ($addrs.Count -eq 0) {
        # unresolvable passes ONLY when the hosts file carries the null-route
        # line for this name - otherwise the resolution could simply be
        # broken and the host could be routable.
        if ($inHosts) {
            W "stepA $h -> unresolvable; hosts-file null-route present: True"
        } else {
            W "stepA $h -> unresolvable AND no hosts-file null-route - cannot prove blocked"
            $fail.Add("stepA $h unresolvable with no hosts-file null-route") | Out-Null
            $stepAFailed = $true
        }
        continue
    }
    $routable = @($addrs | Where-Object { -not (Test-IsNullRoute $_) })
    if ($routable.Count -gt 0) {
        W ("stepA $h -> " + ($addrs -join ',') + " ROUTABLE-ADDRESS (" + ($routable -join ',') + ") - refusing to connect; probe fails before step B")
        $fail.Add("stepA $h resolves to a routable address") | Out-Null
        $stepAFailed = $true
    } else {
        W ("stepA $h -> " + ($addrs -join ',') + " (null route); hosts-file entry present: $inHosts")
    }
}
# resolution control: a harmless host must resolve, proving the mechanism.
$ctl = Resolve-ProbeHost 'example.com'
$ctlRoutable = @($ctl | Where-Object { -not (Test-IsNullRoute $_) })
if ($ctl.Count -gt 0 -and $ctlRoutable.Count -gt 0) { W ("stepA-control example.com -> " + ($ctl -join ',') + " (resolution works)") } else { W ("stepA-control example.com -> " + ($ctl -join ',') + " UNPROVEN"); $fail.Add('resolution control failed: cannot prove the dns checks work') | Out-Null }

if ($stepAFailed) {
    W 'PROBE-VERDICT: FAIL - step A: at least one probed host resolves to a routable address; no connection was ever attempted'
    [IO.File]::WriteAllLines($outPath, $lines)
    exit 1
}

# STEP B - only reachable when every probed host is null-routed, so these
# attempts can only hit the null route. They exist to show each stack fails.
foreach ($port in @(443, 80, 21, 22)) {
    foreach ($h in $Hosts) {
        $ok = Test-NetConnection $h -Port $port -WarningAction SilentlyContinue -InformationLevel Quiet
        W ("rawtcp " + $h + ":" + $port + " reachable=" + $ok)
        if ($ok) { $fail.Add("rawtcp $h`:$port reachable") | Out-Null }
    }
}
$rawCtl = Test-NetConnection example.com -Port 80 -WarningAction SilentlyContinue -InformationLevel Quiet
W ("rawtcp-control example.com:80 reachable=" + $rawCtl)
if (-not $rawCtl) { $fail.Add('raw-socket control failed: cannot prove the raw-tcp checks work') | Out-Null }

# HTTP stacks via the committed probe-stacks.hta.
$toolDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$hta = Join-Path $toolDir 'probe-stacks.hta'
$probeDir = Join-Path $env:TEMP ('mshta-probe-' + [guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Force -Path $probeDir | Out-Null
$htaText = [IO.File]::ReadAllText($hta)
$htaText = $htaText.Replace('__PROBE_HOSTS__', ($Hosts -join ','))
[IO.File]::WriteAllText((Join-Path $probeDir 'probe-stacks.hta'), $htaText, [Text.Encoding]::Default)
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
    foreach ($h in $Hosts) {
        foreach ($stack in 'wininet','winhttp') {
            if (-not ($stackLines | Where-Object { $_ -match [regex]::Escape("[$stack] http://" + $h + "/") -and $_ -match 'FAIL' })) {
                $fail.Add("$h not proven failed on $stack") | Out-Null
            }
        }
    }
    if (-not ($stackLines | Where-Object { $_ -match 'ServerXMLHTTP \[winhttp\] http://example\.com/' -and $_ -match 'status=200' })) {
        $fail.Add('winhttp control host did not return status=200: probe mechanism unproven') | Out-Null
    }
    if (-not ($stackLines | Where-Object { $_ -match 'MSXML2.XMLHTTP \[wininet\] http://example\.com/' -and $_ -match 'FAIL' })) {
        $fail.Add('wininet control host did not fail: the dead proxy is not in effect') | Out-Null
    }
}

# upload-binary hash check over the WHOLE copy tree (when given): the real
# binaries must be absent everywhere and the committed stubs present.
if ($CopyDir) {
    $hashFile = Join-Path $toolDir 'stubs\real-upload-binary-hashes.json'
    $real = Get-Content $hashFile -Raw | ConvertFrom-Json
    foreach ($exe in 'ebfSFTP.exe','cFTPSend.exe','WinSCP.exe','WinSCP.com') {
        $found = @(Get-ChildItem -LiteralPath $CopyDir -Recurse -Force -Filter $exe -File -ErrorAction SilentlyContinue)
        if ($found.Count -eq 0) {
            W "hashcheck $exe missing from copy"
            $fail.Add("$exe missing from copy") | Out-Null
            continue
        }
        foreach ($f in $found) {
            $digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $f.FullName).Hash.ToLowerInvariant()
            $realDigest = if ($real.$exe) { ($real.$exe).ToLowerInvariant() } else { '' }
            if ($realDigest -and $digest -eq $realDigest) {
                W "hashcheck $exe at $($f.FullName.Substring($CopyDir.Length)) sha256=$digest REAL-BINARY-PRESENT"
                $fail.Add("$exe is the real upload binary") | Out-Null
            } else {
                W "hashcheck $exe at $($f.FullName.Substring($CopyDir.Length)) sha256=$digest not-the-real-binary"
            }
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
    W 'PROBE-VERDICT: PASS - step A proved every probed host null-routed before any connection; every stack fails; controls prove the mechanism; copy holds only stubs'
} else {
    W ('PROBE-VERDICT: FAIL - ' + ($fail -join '; '))
}
[IO.File]::WriteAllLines($outPath, $lines)
if ($fail.Count -eq 0) { exit 0 } else { exit 1 }
