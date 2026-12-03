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

# Network safety gate (issue #832). This script never changes any machine
# state: no hosts edits, no proxy edits, and it never touches Windows
# Firewall profiles. The machine must already isolate the BIR hosts; the
# driver PROVES it by running the committed probe (probe-network.ps1) after
# building the instrumented copy and BEFORE mshta ever starts, in the same
# session, and refuses to run unless the probe passes. The probe output is
# copied beside every capture.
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

# The guard above passed: the folder is empty or driver-created. Clean a
# driver-created folder's CONTENTS for the rebuild (never the folder itself,
# so the marker logic stays truthful across runs) and rewrite the marker.
if (Test-Path -LiteralPath $WorkDir -PathType Container) {
    Get-ChildItem -LiteralPath $WorkDir -Force | Remove-Item -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
New-Item -ItemType File -Force -Path (Join-Path $WorkDir '.driver-created') | Out-Null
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

# Stub the upload entry point in the copied VBScript: RenameAndSendFile
# becomes a log-only function that never shells any upload binary. Both the
# live function and RenameAndSendFile_original are replaced wholesale.
$stubbedVbs = @'
' STUBBED-BY-DRIVER: log-only RenameAndSendFile. Never transmits.
' The real functions shell ebfSFTP.exe / cFTPSend.exe with the server
' credentials; in the instrumented copy those binaries are log-only stubs
' too, and this function is replaced so nothing even runs them.
Function RenameAndSendFile(rowfile, eMailAdr, folder, mode, hostName, SSLport, port, username, password)
    Dim fsoS, logS
    Set fsoS = CreateObject("Scripting.FileSystemObject")
    Set logS = fsoS.OpenTextFile(fsoS.GetAbsolutePathName("driver-output") & "\RenameAndSendFile-stub.log", 8, True)
    logS.WriteLine Now & " RenameAndSendFile-stub invoked; host/port/credentials masked; nothing sent"
    logS.Close
    RenameAndSendFile = 1
End Function
Function RenameAndSendFile_original(rowfile, eMailAdr, folder, mode, hostName, SSLport, port, username, password)
    RenameAndSendFile_original = RenameAndSendFile(rowfile, eMailAdr, folder, mode, hostName, SSLport, port, username, password)
End Function
'@
$vbs2 = [IO.File]::ReadAllText($vbsPath, [Text.Encoding]::Default)
# Replace ONLY the two upload functions, keeping every other line of the
# copied runtime (helpers above and below are the form's own and stay).
$liveStart = $vbs2.IndexOf('Function RenameAndSendFile(')
$origStart = $vbs2.IndexOf('Function RenameAndSendFile_original(')
if ($liveStart -lt 0 -or $origStart -lt 0) { throw 'RenameAndSendFile functions not found in copied eBIRTools.vbs' }
$origEnd = $vbs2.IndexOf('End Function', $origStart)
if ($origEnd -lt 0) { throw 'RenameAndSendFile_original end not found' }
$origEnd = $vbs2.IndexOf("`n", $origEnd) + 1
$vbs2 = $vbs2.Substring(0, $liveStart) + $stubbedVbs + "`r`n" + $vbs2.Substring($origEnd)
Write-DefaultText $vbsPath $vbs2

# Replace every upload binary in the copy with the committed log-only stub
# (never the pristine package; the copy is rebuilt on every run).
$stubDir = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'stubs'
foreach ($exe in @('ebfSFTP.exe','cFTPSend.exe','WinSCP.exe','WinSCP.com')) {
    Copy-Item -LiteralPath (Join-Path $stubDir $exe) -Destination (Join-Path $WorkDir $exe) -Force
}


if ($EncryptExe -and (Test-Path -LiteralPath $EncryptExe -PathType Leaf)) {
    Copy-Item -LiteralPath $EncryptExe -Destination (Join-Path $WorkDir 'Encrypt.exe') -Force
}

# Probe gate: the capture may not start unless the probe passes in this
# same session. The probe covers all 14 BIR hosts through raw DNS, raw TCP
# (with a working control) and both HTTP stacks, and hash-checks the copy's
# upload binaries against the real-binary hashes.
$probeScript = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'probe-network.ps1'
& powershell -NoProfile -ExecutionPolicy Bypass -File $probeScript -CopyDir $WorkDir -OutputDir $WorkDir | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "run-capture refuses to start: the network probe did not pass; see $WorkDir\probe-output.txt"
}
Write-Host 'network probe passed (same session); starting capture'

$mshta = Join-Path $env:WINDIR 'System32\mshta.exe'
if (-not (Test-Path -LiteralPath $mshta -PathType Leaf)) { $mshta = 'mshta.exe' }
# Dialog watcher: auto-dismisses IE script-error dialogs (what a human
# operator clicks) and logs every dismissal; the log ships with the capture.
$watcherScript = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'dialog-watcher.ps1'
$watcherLog = Join-Path $WorkDir 'driver-output\dialog-watcher.log'
$watcherMinutes = [math]::Ceiling($TimeoutSec / 60) + 1
$argument = '"' + $workHta + '"'
$existingMshtaIds = @(Get-Process mshta -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
$process = Start-Process -FilePath $mshta -ArgumentList $argument -WorkingDirectory $WorkDir -PassThru
# The watcher only ever touches a "Script Error" window owned by THIS mshta
# process; a same-titled window from anything else is ignored.
$watcher = Start-Process -FilePath 'powershell' -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',('"' + $watcherScript + '"'),'-LogPath',('"' + $watcherLog + '"'),'-Minutes',$watcherMinutes,'-OwnerPid',$process.Id -PassThru -WindowStyle Hidden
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
# The probe output ships beside every capture, as does the watcher log.
Copy-Item -LiteralPath (Join-Path $WorkDir 'probe-output.txt') -Destination (Join-Path $OutputDir 'probe-output.txt') -Force
if ($watcher) { try { Stop-Process -Id $watcher.Id -Force -ErrorAction SilentlyContinue } catch {} }

[pscustomobject]@{
    output_dir = (Resolve-Path -LiteralPath $OutputDir).Path
    work_dir = $WorkDir
    driver_log = Join-Path $OutputDir 'driver.log'
    result = Join-Path $OutputDir 'result.json'
}
