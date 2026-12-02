
# Negative control for the mshta network block: shows the probe SUCCEEDS for a
# harmless host (example.com) when the WinINET proxy block is removed, then the
# block is restored and the probe FAILS again. BIR hosts stay null-routed in
# the hosts file throughout; firewall profiles are never touched.
$ieKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$out = Join-Path $PSScriptRoot 'negative-control.txt'
"--- negative control run $(Get-Date -Format o) ---" | Out-File $out
# save current state
$prevEnable = (Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable
$prevServer = (Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer
"before: ProxyEnable=$prevEnable ProxyServer=$prevServer" | Out-File $out -Append
# 1. block in place: probe must FAIL for wininet
cscript //nologo .\probe-control.vbs | Out-Null
"with-block: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue) | Out-File $out -Append
# 2. remove the proxy block: probe must SUCCEED for example.com
Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value 0
cscript //nologo .\probe-control.vbs | Out-Null
"block-removed: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue) | Out-File $out -Append
# 3. restore the block exactly as it was
Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value $prevEnable
Set-ItemProperty -Path $ieKey -Name ProxyServer -Value $prevServer
cscript //nologo .\probe-control.vbs | Out-Null
"block-restored: " + (Get-Content .\control-result.txt -ErrorAction SilentlyContinue) | Out-File $out -Append
"after: ProxyEnable=$((Get-ItemProperty -Path $ieKey -Name ProxyEnable).ProxyEnable) ProxyServer=$((Get-ItemProperty -Path $ieKey -Name ProxyServer).ProxyServer)" | Out-File $out -Append
"done" | Out-File $out -Append
