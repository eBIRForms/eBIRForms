# negative-control.ps1 - proves the probe can tell blocked from unblocked.
# Never touches Windows Firewall profiles. Restores every machine setting in
# a finally block. Writes negative-control.txt beside itself.
$ErrorActionPreference = 'Continue'
$out = Join-Path $PSScriptRoot 'negative-control.txt'
$lines = New-Object System.Collections.Generic.List[string]
function W([string]$s) { $script:lines.Add($s) }
W ("negative control run " + (Get-Date -Format o))

$hostsFile = Join-Path $env:WINDIR 'System32\drivers\etc\hosts'
$probeHost = 'ws1.birgovph.com'
$original = [IO.File]::ReadAllText($hostsFile)
$hadEntry = $original -match ('0\.0\.0\.0\s+' + [regex]::Escape($probeHost))
W "hosts entry for $probeHost present before: $hadEntry"

# 1. hosts control: remove the null-route temporarily; the host must then
#    resolve to a real address (proving the hosts file is what blocks it).
try {
    if ($hadEntry) {
        $stripped = ($original -split "`r?`n" | Where-Object { $_ -notmatch ('0\.0\.0\.0\s+' + [regex]::Escape($probeHost)) }) -join "`r`n"
        [IO.File]::WriteAllText($hostsFile, $stripped)
        $a = $null
        try { $a = (Resolve-DnsName $probeHost -Type A -ErrorAction Stop | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress } catch {}
        W "with hosts entry removed: $probeHost resolves to $a"
        if (-not $a -or $a -eq '0.0.0.0') { W 'HOSTS-CONTROL-INCONCLUSIVE: still no real address (upstream block or resolver cache)' } else { W 'hosts-control: PASS - removal yields a real address' }
    } else {
        W 'hosts-control: SKIPPED - no null-route entry was present to remove'
    }
}
finally {
    [IO.File]::WriteAllText($hostsFile, $original)
    $check = (Resolve-DnsName $probeHost -Type A -ErrorAction SilentlyContinue | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress
    W "hosts file restored in finally; $probeHost now resolves to $check"
}

# 2. proxy control: with the WinINET proxy removed, the WinINET probe of a
#    harmless host must succeed; restored in the same finally discipline.
$ieKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$prevEnable = (Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable
$prevServer = (Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer
W "before: ProxyEnable=$prevEnable ProxyServer=$prevServer"
function Invoke-ControlProbe {
    $vbs = Join-Path $env:TEMP 'neg-control-probe.vbs'
    [IO.File]::WriteAllText($vbs, "On Error Resume Next`r`nSet x = CreateObject(""MSXML2.XMLHTTP"")`r`nx.open ""GET"", ""http://example.com/?cb="" & Timer(), False`r`nx.send`r`nSet f = CreateObject(""Scripting.FileSystemObject"").CreateTextFile(""" + (Join-Path $env:TEMP 'neg-control-result.txt') + """, True)`r`nIf Err.Number <> 0 Then`r`nf.WriteLine ""FAIL err="" & Err.Number`r`nElse`r`nf.WriteLine ""status="" & x.status`r`nEnd If`r`nf.Close`r`n")
    if (Test-Path (Join-Path $env:TEMP 'neg-control-result.txt')) { Remove-Item (Join-Path $env:TEMP 'neg-control-result.txt') -Force }
    cscript //nologo $vbs | Out-Null
    if (Test-Path (Join-Path $env:TEMP 'neg-control-result.txt')) { return (Get-Content (Join-Path $env:TEMP 'neg-control-result.txt') -Raw).Trim() }
    return 'no output'
}
try {
    W ("with-block: " + (Invoke-ControlProbe))
    Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value 0
    W ("block-removed: " + (Invoke-ControlProbe))
}
finally {
    Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value $prevEnable
    Set-ItemProperty -Path $ieKey -Name ProxyServer -Value $prevServer
    W ("after: ProxyEnable=" + (Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable + " ProxyServer=" + (Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer)
    W ("block-restored: " + (Invoke-ControlProbe))
}
W 'done'
[IO.File]::WriteAllLines($out, $lines)
