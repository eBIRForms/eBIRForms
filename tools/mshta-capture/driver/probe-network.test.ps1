# probe-network.test.ps1 - the fake-resolver test of probe-network.ps1
# (issue #832): when resolution returns a ROUTABLE address, the probe must
# fail in step A and no connect call may be made - no rawtcp line, no
# probe-stacks run, nothing. Writes probe-test.txt beside itself.
$ErrorActionPreference = 'Continue'
$out = Join-Path $PSScriptRoot 'probe-test.txt'
$lines = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("probe fake-resolver test " + (Get-Date -Format o))

$workDir = Join-Path $env:TEMP ('probe-test-' + [guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Force -Path $workDir | Out-Null
$fakePath = Join-Path $workDir 'fake-dns.json'
# every probed host "resolves" to a routable address through the fake hook
[IO.File]::WriteAllText($fakePath, '{"ws1.birgovph.com":"66.45.229.205","example.com":"93.184.216.34"}')

& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'probe-network.ps1') -Hosts 'ws1.birgovph.com' -OutputDir $workDir -DnsResultsFile $fakePath -HtaTimeoutSec 10 | Out-Null
$rc = $LASTEXITCODE
$probeLines = Get-Content (Join-Path $workDir 'probe-output.txt') -ErrorAction SilentlyContinue
W ("probe exit code with routable fake answer: " + $rc + " (must be 1)")
$tcpLines = @($probeLines | Where-Object { $_ -match '^rawtcp ' })
$htaLines = @($probeLines | Where-Object { $_ -match 'probe-stacks|MSXML' })
W ("connect attempts in output (must be 0): rawtcp=" + $tcpLines.Count + " http=" + $htaLines.Count)
W ("stepA line: " + (@($probeLines | Where-Object { $_ -match 'ROUTABLE' }) | Select-Object -First 1))
W ("verdict: " + ($probeLines | Select-Object -Last 1))
$pass = ($rc -eq 1) -and ($tcpLines.Count -eq 0) -and ($htaLines.Count -eq 0)
# negative leg: the same probe with a null-route fake answer must reach
# step B (connections attempted, all hitting the null route).
[IO.File]::WriteAllText($fakePath, '{"ws1.birgovph.com":"0.0.0.0","example.com":"93.184.216.34"}')
if (Test-Path (Join-Path $workDir 'probe-output.txt')) { Remove-Item (Join-Path $workDir 'probe-output.txt') -Force }
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'probe-network.ps1') -Hosts 'ws1.birgovph.com' -OutputDir $workDir -DnsResultsFile $fakePath -HtaTimeoutSec 30 | Out-Null
$rc2 = $LASTEXITCODE
$probeLines2 = Get-Content (Join-Path $workDir 'probe-output.txt') -ErrorAction SilentlyContinue
$tcpLines2 = @($probeLines2 | Where-Object { $_ -match '^rawtcp ' })
W ("null-route fake answer: exit=" + $rc2 + " rawtcp lines (must be 4: 443/80/21/22): " + $tcpLines2.Count)
if ($tcpLines2.Count -ne 4) { $pass = $false }
Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
if ($pass) { W 'PROBE-TEST: PASS - a routable answer means no connect call is ever made' } else { W 'PROBE-TEST: FAIL' }
[IO.File]::WriteAllLines($out, $lines)
if ($pass) { exit 0 } else { exit 1 }
