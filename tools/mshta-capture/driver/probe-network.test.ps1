# probe-network.test.ps1 - the fake-resolver test of probe-network.ps1
# (issue #832): when resolution returns a ROUTABLE address - of EITHER
# family, in ANY answer position - the probe must fail in step A and no
# connect call may be made. An unresolvable name passes only when the hosts
# file carries its null-route line. Writes probe-test.txt beside itself.
$ErrorActionPreference = 'Continue'
$out = Join-Path $PSScriptRoot 'probe-test.txt'
$lines = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("probe fake-resolver test " + (Get-Date -Format o))
$pass = $true

function Run-FakeCase([string]$label, [string]$json, [string]$hostUnderTest, [int]$expectRc, [int]$expectTcpLines, [string]$expectInOutput) {
    $workDir = Join-Path $env:TEMP ('probe-test-' + [guid]::NewGuid().ToString('n'))
    New-Item -ItemType Directory -Force -Path $workDir | Out-Null
    $fakePath = Join-Path $workDir 'fake-dns.json'
    [IO.File]::WriteAllText($fakePath, $json)
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'probe-network.ps1') -Hosts $hostUnderTest -OutputDir $workDir -DnsResultsFile $fakePath -HtaTimeoutSec 15 | Out-Null
    $rc = $LASTEXITCODE
    $probeLines = @(Get-Content (Join-Path $workDir 'probe-output.txt') -ErrorAction SilentlyContinue)
    $tcpLines = @($probeLines | Where-Object { $_ -match '^rawtcp ' })
    $stepA = (@($probeLines | Where-Object { $_ -match ('stepA ' + [regex]::Escape($hostUnderTest)) }) | Select-Object -First 1)
    $okRc = ($rc -eq $expectRc)
    $okTcp = ($tcpLines.Count -eq $expectTcpLines)
    $okOut = (-not $expectInOutput) -or (@($probeLines | Where-Object { $_ -match $expectInOutput }).Count -gt 0)
    W ("$label exit=$rc (expect $expectRc) rawtcp-lines=$($tcpLines.Count) (expect $expectTcpLines) pattern-found=$okOut")
    W ("$label stepA: " + $stepA)
    if (-not ($okRc -and $okTcp -and $okOut)) { $script:pass = $false; W "$label FAILED" } else { W "$label passed" }
    Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
}

# 1. routable AAAA beside a null A: must fail in step A with zero connects.
Run-FakeCase 'case1-routable-aaaa' '{"fake1.test":["0.0.0.0","2001:4860:4860::8888"],"example.com":"93.184.216.34"}' 'fake1.test' 1 0 'ROUTABLE'

# 2. two A answers where the second is routable: must fail in step A.
Run-FakeCase 'case2-second-a-routable' '{"fake2.test":["0.0.0.0","66.45.229.205"],"example.com":"93.184.216.34"}' 'fake2.test' 1 0 'ROUTABLE'

# 3. unresolvable name with no hosts-file null-route: must fail in step A.
#    (the fake file simply has no entry for the host, and no real machine
#    hosts entry exists for this made-up name either)
Run-FakeCase 'case3-unresolvable-no-hosts-line' '{"example.com":"93.184.216.34"}' 'never-in-hosts-file.invalid' 1 0 'unresolvable AND no hosts-file null-route'

# 4. positive leg: null A + null AAAA answers pass step A and reach step B
#    (4 port lines, all hitting the null route).
Run-FakeCase 'case4-all-null' '{"fake4.test":["0.0.0.0","::1"],"example.com":"93.184.216.34"}' 'fake4.test' 0 4 'null route'

if ($pass) { W 'PROBE-TEST: PASS - a routable answer of either family means no connect call is ever made; unresolvable requires the hosts line' } else { W 'PROBE-TEST: FAIL' }
[IO.File]::WriteAllLines($out, $lines)
if ($pass) { exit 0 } else { exit 1 }
