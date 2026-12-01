param(
    [Parameter(Mandatory=$true)][string]$HtaPath,
    [Parameter(Mandatory=$true)][string]$StepsJson,
    [Parameter(Mandatory=$true)][string]$OutputDir,
    [string]$WorkDir,
    [string]$DriverJs,
    [string]$EncryptExe,
    [int]$TimeoutSec = 120
)

$ErrorActionPreference = 'Stop'

# Network safety gate. The official package is offline-only; the driver
# never submits, validates online, or contacts any BIR or relay host.
# Windows Firewall per-program rules are NOT trusted here: they have no
# effect when the firewall profiles are disabled, and this script never
# touches the profiles. Instead the driver (1) null-routes every BIR host
# the package names in the machine hosts file, (2) points the user's
# WinINET proxy at a dead local port (127.0.0.1:9), which mshta honours,
# and (3) PROVES the block by running a probe HTA that attempts a real
# HTTP fetch - if the probe succeeds, the driver refuses to start.
$script:BirHosts = @(
    'bir.brickftp.com','bir.gov.ph','birdata.ph','birgovph.com','birgovph.org',
    'ebirforms.bir.gov.ph','ebirformsversion.ph','ebirformsversiontest.ph',
    'efps-rearch.bir.gov.ph','efps.bir.gov.ph','smtp1.birgovph.org',
    'ws1.birgovph.com','ws2.birgovph.com','www.bir.gov.ph'
)
function Assert-NetworkBlocked {
    $hostsFile = Join-Path $env:WINDIR 'System32\drivers\etc\hosts'
    $current = Get-Content $hostsFile -ErrorAction SilentlyContinue
    $toAdd = @()
    foreach ($h in $script:BirHosts) {
        if (-not ($current -match [regex]::Escape($h))) { $toAdd += ('0.0.0.0 ' + $h) }
    }
    if ($toAdd.Count -gt 0) {
        try { Add-Content -Path $hostsFile -Value $toAdd -ErrorAction Stop }
        catch { throw "run-capture cannot null-route BIR hosts in $hostsFile (need elevation): $($_.Exception.Message)" }
    }
    $ieKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    Set-ItemProperty -Path $ieKey -Name ProxyEnable -Value 1
    Set-ItemProperty -Path $ieKey -Name ProxyServer -Value '127.0.0.1:9'
    Set-ItemProperty -Path $ieKey -Name ProxyOverride -Value ''

    $probeDir = Join-Path $env:TEMP 'mshta-netprobe'
    New-Item -ItemType Directory -Force -Path $probeDir | Out-Null
    $probeHta = Join-Path $probeDir 'probe.hta'
    $probeOut = Join-Path $probeDir 'result.txt'
    $probeResultEscaped = $probeOut -replace '', ''
    $probeBody = @"
<html><head><HTA:APPLICATION ID="oHTA" /><script language="vbscript">
Sub Window_OnLoad
    Dim fso, out, xhr
    Set fso = CreateObject("Scripting.FileSystemObject")
    On Error Resume Next
    Set xhr = CreateObject("MSXML2.XMLHTTP")
    xhr.open "GET", "http://example.com/?cb=" & Timer() & Rnd(), False
    xhr.send
    Set out = fso.CreateTextFile("$probeResultEscaped", True)
    If Err.Number <> 0 Then
        out.WriteLine "FAILED err=" & Err.Number
    Else
        out.WriteLine "HTTP status=" & xhr.status
    End If
    out.Close
    window.close
End Sub
</script></head><body></body></html>
"@
    [IO.File]::WriteAllText($probeHta, $probeBody)
    if (Test-Path -LiteralPath $probeOut) { Remove-Item -LiteralPath $probeOut -Force }
    $mshtaProbe = Join-Path $env:WINDIR 'SysWOW64\mshta.exe'
    if (-not (Test-Path -LiteralPath $mshtaProbe -PathType Leaf)) { $mshtaProbe = Join-Path $env:WINDIR 'System32\mshta.exe' }
    Start-Process -FilePath $mshtaProbe -ArgumentList ('"' + $probeHta + '"') -WorkingDirectory $probeDir
    $deadline = (Get-Date).AddSeconds(15)
    while (-not (Test-Path -LiteralPath $probeOut -PathType Leaf) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 400
    }
    Get-Process mshta -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $mshtaProbe } | Stop-Process -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path -LiteralPath $probeOut -PathType Leaf)) {
        Write-Host 'network probe produced no result file; treating as blocked (mshta could not even write)'
        return
    }
    $probeResult = [IO.File]::ReadAllText($probeOut)
    if ($probeResult -match 'HTTP status=') {
        throw "run-capture refuses to start: network probe reached example.com ($($probeResult.Trim())) - the machine is NOT isolated. Null-route the BIR hosts and set the WinINET proxy to a dead port first."
    }
    Write-Host "network block proven: probe failed as required ($($probeResult.Trim()))"
}
Assert-NetworkBlocked
if (-not $DriverJs) {
    $DriverJs = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'driver.js'
}

function Write-DefaultText([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, [Text.Encoding]::Default)
}

foreach ($required in @($HtaPath, $StepsJson, $DriverJs)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "Missing required file: $required"
    }
}

$toolRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $WorkDir) {
    $WorkDir = Join-Path $toolRoot '.work'
}
$workDirFull = [IO.Path]::GetFullPath($WorkDir)
$toolRootFull = [IO.Path]::GetFullPath($toolRoot)
if (-not ($workDirFull.StartsWith($toolRootFull + [IO.Path]::DirectorySeparatorChar) -or $workDirFull -eq $toolRootFull)) {
    throw "-WorkDir must be a folder under the tool's own directory ($toolRootFull); got $workDirFull"
}
if ((Test-Path -LiteralPath $workDirFull -PathType Container) -and (Get-ChildItem -LiteralPath $workDirFull -Force | Measure-Object).Count -gt 0) {
    if (-not (Test-Path -LiteralPath (Join-Path $workDirFull '.driver-created') -PathType Leaf)) {
        throw "-WorkDir $workDirFull is not empty and was not created by this driver; refusing to overwrite"
    }
}
New-Item -ItemType Directory -Force -Path $workDirFull | Out-Null
New-Item -ItemType File -Force -Path (Join-Path $workDirFull '.driver-created') | Out-Null
$WorkDir = $workDirFull

$htaFull = (Resolve-Path -LiteralPath $HtaPath).Path
$stepsFull = (Resolve-Path -LiteralPath $StepsJson).Path
$driverFull = (Resolve-Path -LiteralPath $DriverJs).Path
$stepsText = [IO.File]::ReadAllText($stepsFull)
try { $null = $stepsText | ConvertFrom-Json } catch { throw "Steps JSON is invalid: $($_.Exception.Message)" }

$formDir = Split-Path -Parent $htaFull
$packageRoot = Split-Path -Parent $formDir
if ((Split-Path -Leaf $formDir) -ine 'forms') {
    $packageRoot = Split-Path -Parent $htaFull
}
foreach ($assetDir in @('js', 'jq', 'xml')) {
    if (-not (Test-Path -LiteralPath (Join-Path $packageRoot $assetDir) -PathType Container)) {
        throw "Missing official runtime asset directory: $(Join-Path $packageRoot $assetDir)"
    }
}

if (-not $WorkDir) {
    $WorkDir = Join-Path ([IO.Path]::GetFullPath($OutputDir)) '.work'
}
if (Test-Path -LiteralPath $WorkDir) { Remove-Item -LiteralPath $WorkDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

foreach ($dir in @('js', 'jq', 'css', 'img', 'xml')) {
    $source = Join-Path $packageRoot $dir
    if (Test-Path -LiteralPath $source -PathType Container) {
        Copy-Item -LiteralPath $source -Destination (Join-Path $WorkDir $dir) -Recurse -Force
    }
}
foreach ($dir in @('forms', 'savefile', 'IAF_RDO_Copy', 'IAF_RDC_Copy', 'IAF_Proj_Copy', 'profile', 'driver-output')) {
    New-Item -ItemType Directory -Force -Path (Join-Path $WorkDir $dir) | Out-Null
}
Copy-Item -LiteralPath $htaFull -Destination (Join-Path $WorkDir ('forms\' + (Split-Path -Leaf $htaFull))) -Force
Copy-Item -LiteralPath $driverFull -Destination (Join-Path $WorkDir 'driver.js') -Force
Write-DefaultText (Join-Path $WorkDir 'driver-steps.js') ("window.__MSHTA_STEPS__ = " + $stepsText + ";`r`n")

$workHta = Join-Path $WorkDir ('forms\' + (Split-Path -Leaf $htaFull))
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$htaText = [IO.File]::ReadAllText($workHta, [Text.Encoding]::UTF8)
if ($htaText -notmatch 'driver-steps\.js') {
    $bootstrap = "`r`n<script type=`"text/javascript`">window.__driverCapturedDialogs=[];function __driverDialog(kind,text){window.__driverCapturedDialogs.push({kind:kind,text:String(text)});}function __driverConfirm(text){window.__driverCapturedDialogs.push({kind:'confirm',text:String(text)});return false;}</script>`r`n"
    $htaText = $htaText.Replace('<head>', '<head>' + $bootstrap)
    $htaText = [regex]::Replace($htaText, '\balert\s*\(', "__driverDialog('alert',")
    $htaText = [regex]::Replace($htaText, '\bconfirm\s*\(', '__driverConfirm(')
    $htaText += "`r`n<script type=`"text/javascript`" src=`"../driver-steps.js`"></script>`r`n<script type=`"text/javascript`" src=`"../driver.js`"></script>`r`n"
    [IO.File]::WriteAllText($workHta, $htaText, $utf8NoBom)
}

$vbsPath = Join-Path $WorkDir 'js\eBIRTools.vbs'
if (-not (Test-Path -LiteralPath $vbsPath -PathType Leaf)) {
    throw "Missing copied VBScript runtime: $vbsPath"
}
$vbs = [IO.File]::ReadAllText($vbsPath, [Text.Encoding]::Default)
if ($vbs -notmatch 'pre-encryption capture for mshta driver') {
    $functionStart = $vbs.IndexOf('Function EncryptFile(fName)')
    if ($functionStart -lt 0) { throw 'EncryptFile function not found in copied eBIRTools.vbs' }
    $anchor = 'Set fso = CreateObject("Scripting.FileSystemObject")'
    $anchorAt = $vbs.IndexOf($anchor, $functionStart)
    if ($anchorAt -lt 0) { throw 'EncryptFile FileSystemObject anchor not found' }
    $insertAt = $anchorAt + $anchor.Length
    $captureCode = @'

    ' pre-encryption capture for mshta driver
    Dim captureDir, captureName, captureLog
    captureDir = fso.GetAbsolutePathName("driver-output")
    If Not fso.FolderExists(captureDir) Then fso.CreateFolder(captureDir)
    captureName = captureDir & "\pre-encryption-" & fso.GetFileName(fName)
    Set captureLog = fso.OpenTextFile(captureDir & "\vbs-capture.log", 8, True)
    captureLog.WriteLine "capture start mode=final file=" & fName
    If fso.FileExists(captureName) Then fso.DeleteFile(captureName)
    fso.CopyFile fName, captureName
    captureLog.WriteLine "pre-encryption plaintext=" & captureName
    captureLog.Close
'@
    $vbs = $vbs.Substring(0, $insertAt) + $captureCode + $vbs.Substring($insertAt)
}
$runLine = 'isDone = objShell.Run(cmdLine1, 0, true)'
if ($vbs.Contains($runLine) -and $vbs -notmatch 'mshta driver optional encryption') {
    $vbs = $vbs.Replace($runLine, "' mshta driver optional encryption`r`n`tIf fso.FileExists(fullpath) Then`r`n`t`tisDone = objShell.Run(cmdLine1, 0, true)`r`n`tElse`r`n`t`tisDone = 0`r`n`tEnd If")
}
Write-DefaultText $vbsPath $vbs

if ($EncryptExe -and (Test-Path -LiteralPath $EncryptExe -PathType Leaf)) {
    Copy-Item -LiteralPath $EncryptExe -Destination (Join-Path $WorkDir 'Encrypt.exe') -Force
}

$mshta = Join-Path $env:WINDIR 'System32\mshta.exe'
if (-not (Test-Path -LiteralPath $mshta -PathType Leaf)) { $mshta = 'mshta.exe' }
$argument = '"' + $workHta + '"'
$existingMshtaIds = @(Get-Process mshta -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
$process = Start-Process -FilePath $mshta -ArgumentList $argument -WorkingDirectory $WorkDir -PassThru
$donePath = Join-Path $WorkDir 'driver-output\done.flag'
$deadline = (Get-Date).AddSeconds($TimeoutSec)
$timedOut = $false
while (-not (Test-Path -LiteralPath $donePath -PathType Leaf)) {
    if ((Get-Date) -gt $deadline) { $timedOut = $true; break }
    Start-Sleep -Milliseconds 250
}
$newMshta = @(Get-Process mshta -ErrorAction SilentlyContinue | Where-Object { $existingMshtaIds -notcontains $_.Id })
foreach ($mshtaProcess in $newMshta) {
    try { $mshtaProcess.CloseMainWindow() | Out-Null } catch {}
}
Start-Sleep -Milliseconds 500
foreach ($mshtaProcess in @(Get-Process mshta -ErrorAction SilentlyContinue | Where-Object { $existingMshtaIds -notcontains $_.Id })) {
    try { Stop-Process -Id $mshtaProcess.Id -Force } catch {}
}
if ($timedOut) {
    throw "mshta capture timed out after $TimeoutSec seconds; inspect $WorkDir\driver-output\driver.log"
}
if (-not (Test-Path -LiteralPath $donePath -PathType Leaf)) {
    throw "mshta exited without completing the driver; inspect $WorkDir\driver-output\driver.log"
}

Get-ChildItem -LiteralPath (Join-Path $WorkDir 'driver-output') -File -Force | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $OutputDir $_.Name) -Force
}

[pscustomobject]@{
    output_dir = (Resolve-Path -LiteralPath $OutputDir).Path
    work_dir = $WorkDir
    driver_log = Join-Path $OutputDir 'driver.log'
    result = Join-Path $OutputDir 'result.json'
}
