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
