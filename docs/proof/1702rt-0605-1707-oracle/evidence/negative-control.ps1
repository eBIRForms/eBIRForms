# Negative control for the mshta network block. Never touches firewall profiles.
$ieKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$out = Join-Path $PSScriptRoot 'negative-control.txt'
$prevEnable = (Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable
$prevServer = (Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer
Set-Content $out ("--- negative control run " + (Get-Date -Format o) + " ---") -Encoding ascii
Add-Content $out "before: ProxyEnable=$prevEnable ProxyServer=$prevServer" -Encoding ascii
try {
    # 1. block in place: probe must FAIL for wininet
    cscript //nologo .\probe-control.vbs | Out-Null
    Add-Content $out ("with-block: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue)) -Encoding ascii
    # 2. hosts control: a BIR host must be null-routed RIGHT NOW (resolves to 0.0.0.0)
    $r = Resolve-DnsName ws1.birgovph.com -ErrorAction SilentlyContinue
    $a = ($r | Where-Object Type -eq 'A' | Select-Object -First 1).IPAddress
    Add-Content $out "hosts-control ws1.birgovph.com resolves-to: $a" -Encoding ascii
    # 3. remove the proxy block: probe must SUCCEED for example.com (harmless host)
    Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value 0
    cscript //nologo .\probe-control.vbs | Out-Null
    Add-Content $out ("block-removed: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue)) -Encoding ascii
}
finally {
    # always restore the block exactly as it was
    Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value $prevEnable
    Set-ItemProperty -Path $ieKey -Name ProxyServer -Value $prevServer
}
cscript //nologo .\probe-control.vbs | Out-Null
Add-Content $out ("block-restored: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue)) -Encoding ascii
Add-Content $out ("after: ProxyEnable=" + (Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable + " ProxyServer=" + (Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer) -Encoding ascii
Add-Content $out "done" -Encoding ascii
