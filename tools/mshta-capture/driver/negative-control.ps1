# negative-control.ps1 - proves the redesigned probe can tell blocked from
# unblocked, using ONLY the harmless host example.com: never a BIR host,
# never with a BIR block removed. Restores the hosts file in a finally
# block. Writes negative-control.txt beside itself.
$ErrorActionPreference = 'Continue'
$out = Join-Path $PSScriptRoot 'negative-control.txt'
$lines = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("negative control run " + (Get-Date -Format o))

$toolDir = $PSScriptRoot
$hostsFile = Join-Path $env:WINDIR 'System32\drivers\etc\hosts'
$original = [IO.File]::ReadAllText($hostsFile)
$target = 'example.org'  # NOT example.com: the probe uses example.com internally as its live control, so the flip target must be a different harmless host
$workDir = Join-Path $env:TEMP ('neg-control-' + [guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Force -Path $workDir | Out-Null

# 1. baseline: probe example.com as-is (routable). The probe MUST FAIL in
#    step A - and because step A fails first, no connection is attempted.
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $toolDir 'probe-network.ps1') -Hosts $target -OutputDir $workDir -HtaTimeoutSec 20 | Out-Null
$rc1 = $LASTEXITCODE
$lines1 = Get-Content (Join-Path $workDir 'probe-output.txt')
W ("unblocked-control probe exit=" + $rc1 + " (must be 1)")
W ("unblocked-control verdict: " + ($lines1 | Select-Object -Last 1))
W ("unblocked-control attempted connections (must be 0): " + (@($lines1 | Where-Object { $_ -match '^rawtcp ' }).Count))
if ($rc1 -ne 1) { W 'NEGCONTROL-FAIL: probe did not refuse a routable host' }
if (@($lines1 | Where-Object { $_ -match '^rawtcp ' }).Count -ne 0) { W 'NEGCONTROL-FAIL: probe connected despite the routable answer' }

# 2. with example.com null-routed in hosts, the probe's step A passes for it
#    and step B shows the failed connects: the probe CAN pass a null-routed
#    host. Restored in finally.
try {
    [IO.File]::WriteAllText($hostsFile, $original.TrimEnd() + "`r`n0.0.0.0 $target`r`n")
    # flush the resolver cache so the new entry is what resolution returns
    ipconfig /flushdns | Out-Null
    Start-Sleep -Seconds 1
    $check = $null
    try { $check = (Resolve-DnsName $target -Type A -ErrorAction Stop | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress } catch {}
    W "with null-route added: $target resolves to $check"
    if (Test-Path (Join-Path $workDir 'probe-output.txt')) { Remove-Item (Join-Path $workDir 'probe-output.txt') -Force }
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $toolDir 'probe-network.ps1') -Hosts $target -OutputDir $workDir -HtaTimeoutSec 30 | Out-Null
    $rc2 = $LASTEXITCODE
    $lines2 = Get-Content (Join-Path $workDir 'probe-output.txt') -ErrorAction SilentlyContinue
    W ("blocked-control probe exit=" + $rc2)
    if ($lines2) {
        W ("blocked-control stepA line: " + (@($lines2 | Where-Object { $_ -match ('stepA ' + $target) }) | Select-Object -First 1))
        W ("blocked-control verdict: " + ($lines2 | Select-Object -Last 1))
    }
}
finally {
    [IO.File]::WriteAllText($hostsFile, $original)
    ipconfig /flushdns | Out-Null
    $check2 = $null
    try { $check2 = (Resolve-DnsName $target -Type A -ErrorAction Stop | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress } catch {}
    W "hosts file restored in finally; $target resolves to $check2"
}
Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
W 'done'
[IO.File]::WriteAllLines($out, $lines)
