<#
.SYNOPSIS
    Install or verify the Windows printer matrix used by printing proofs.

.DESCRIPTION
    Idempotent setup for CI and proof machines. The matrix is:

      * Microsoft Print to PDF
      * Microsoft XPS Document Writer
      * Microsoft PS Class Driver on the FILE: port
      * Ghostscript, which renders PostScript emitted by the PS class driver

    The script does not change regional settings unless -SetLetterRegion is
    passed. -RequireLetterRegion verifies the en-US/United States configuration
    used for the Letter-default run.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\setup-windows-printer-matrix.ps1 -RequireLetterRegion
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$RequireLetterRegion,
    [switch]$SetLetterRegion,
    [string]$PostScriptPrinterName = 'eBIRForms PostScript FILE'
)

$ErrorActionPreference = 'Stop'
$GhostscriptVersion = '10.8.1'
$GhostscriptWingetVersion = '10.08.1'

function Write-Step($msg) { Write-Host "`n==> $msg" -ForegroundColor Cyan }

function Assert-Administrator {
    $principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run this script from an elevated PowerShell session.'
    }
}

function Enable-PrintFeature([string]$FeatureName) {
    $feature = Get-WindowsOptionalFeature -Online -FeatureName $FeatureName
    if ($feature.State -eq 'Enabled') {
        return
    }
    if ($Check) {
        throw "Windows optional feature $FeatureName is $($feature.State)"
    }
    Write-Step "Enabling Windows optional feature $FeatureName"
    $result = Enable-WindowsOptionalFeature -Online -FeatureName $FeatureName -All -NoRestart
    if ($result.RestartNeeded) {
        throw "Windows optional feature $FeatureName requires a restart before printing can be configured"
    }
}

function Start-PrintSpooler {
    $spooler = Get-Service -Name Spooler
    if ($spooler.Status -eq 'Running' -and $spooler.StartType -eq 'Automatic') {
        return
    }
    if ($Check) {
        throw "Print Spooler is $($spooler.Status), start type $($spooler.StartType)"
    }
    Write-Step 'Starting Print Spooler'
    Set-Service -Name Spooler -StartupType Automatic
    if ($spooler.Status -ne 'Running') {
        Start-Service -Name Spooler
    }
}

function Ensure-PrinterPort([string]$Name) {
    if (Get-PrinterPort -Name $Name -ErrorAction SilentlyContinue) {
        return
    }
    if ($Check) {
        throw "Printer port $Name is missing"
    }
    Write-Step "Adding printer port $Name"
    $null = Add-PrinterPort -Name $Name
}

function Ensure-PrinterDriver([string]$Name) {
    if (Get-PrinterDriver -Name $Name -ErrorAction SilentlyContinue) {
        return
    }
    if ($Check) {
        throw "Printer driver $Name is missing"
    }
    Write-Step "Adding printer driver $Name"
    $null = Add-PrinterDriver -Name $Name
}

function Ensure-Printer([string]$Name, [string]$DriverName, [string]$PortName, [bool]$RequirePort) {
    $printer = Get-Printer -Name $Name -ErrorAction SilentlyContinue
    if ($printer) {
        if ($printer.DriverName -ne $DriverName) {
            throw "Printer $Name uses driver $($printer.DriverName), expected $DriverName"
        }
        if ($RequirePort -and $printer.PortName -ne $PortName) {
            throw "Printer $Name uses port $($printer.PortName), expected $PortName"
        }
        return
    }
    if ($Check) {
        throw "Printer $Name is missing"
    }
    Write-Step "Adding printer $Name"
    $null = Add-Printer -Name $Name -DriverName $DriverName -PortName $PortName
}

function Find-Ghostscript {
    $command = Get-Command gswin64c.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) {
        return $command.Source
    }
    $root = Join-Path $env:ProgramFiles 'gs'
    if (-not (Test-Path $root)) {
        return $null
    }
    $versions = Get-ChildItem $root -Directory -ErrorAction SilentlyContinue | Sort-Object {
        try { [version]($_.Name -replace '^gs', '') } catch { [version]'0.0' }
    } -Descending
    foreach ($version in $versions) {
        $candidate = Join-Path $version.FullName 'bin\gswin64c.exe'
        if (Test-Path $candidate) {
            return $candidate
        }
    }
    return $null
}

function Get-GhostscriptVersion([string]$Path) {
    $output = & $Path --version 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $output) {
        return $null
    }
    return ([string]($output | Select-Object -First 1)).Trim()
}

function Test-PinnedGhostscript([string]$Path) {
    $version = Get-GhostscriptVersion $Path
    if (-not $version) {
        return $false
    }
    try {
        return [version]$version -eq [version]$GhostscriptVersion
    } catch {
        return $false
    }
}

function Install-Ghostscript {
    if (Get-Command choco.exe -ErrorAction SilentlyContinue) {
        Write-Step "Installing Ghostscript $GhostscriptVersion with Chocolatey"
        & choco.exe install ghostscript --version=$GhostscriptVersion -y --no-progress
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010) {
            throw "Chocolatey Ghostscript install failed with exit code $LASTEXITCODE"
        }
        return
    }
    if (Get-Command winget.exe -ErrorAction SilentlyContinue) {
        Write-Step "Installing Ghostscript $GhostscriptWingetVersion with winget"
        & winget.exe install --id ArtifexSoftware.Ghostscript --exact --version $GhostscriptWingetVersion --accept-package-agreements --accept-source-agreements --disable-interactivity
        if ($LASTEXITCODE -ne 0) {
            throw "winget Ghostscript install failed with exit code $LASTEXITCODE"
        }
        return
    }
    throw 'Ghostscript is missing and neither Chocolatey nor winget is available'
}

function Test-Ghostscript([string]$Path) {
    $directory = Join-Path ([IO.Path]::GetTempPath()) ("ebir-gs-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $directory | Out-Null
    try {
        $source = Join-Path $directory 'probe.ps'
        $png = Join-Path $directory 'probe.png'
        @'
%!PS-Adobe-3.0
%%BoundingBox: 0 0 100 100
0 0 0 setrgbcolor
10 10 moveto 90 10 lineto 90 90 lineto 10 90 lineto closepath stroke
showpage
'@ | Set-Content -Path $source -Encoding Ascii
        & $Path -q -dBATCH -dNOPAUSE -sDEVICE=png16m -r150 "-sOutputFile=$png" $source | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "Ghostscript render probe failed with exit code $LASTEXITCODE"
        }
        if (-not (Test-Path $png) -or (Get-Item $png).Length -eq 0) {
            throw 'Ghostscript render probe did not write a nonempty PNG'
        }
    } finally {
        Remove-Item -Path $directory -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Test-LetterRegion {
    $culture = [Globalization.CultureInfo]::CurrentCulture.Name
    try {
        $persisted = Get-ItemProperty 'HKCU:\Control Panel\International' -Name LocaleName -ErrorAction Stop
        if ($persisted.LocaleName) {
            $culture = [string]$persisted.LocaleName
        }
    } catch {
        # An uncustomized user can have no LocaleName value; the current culture is the fallback.
    }
    $geoId = $null
    if (Get-Command Get-WinHomeLocation -ErrorAction SilentlyContinue) {
        $geoId = (Get-WinHomeLocation).GeoId
    }
    [pscustomobject]@{
        Culture = $culture
        GeoId = $geoId
        IsLetterDefault = ($culture -eq 'en-US' -and $geoId -eq 244)
    }
}

if (-not $Check) {
    Assert-Administrator
}

if ($SetLetterRegion) {
    if ($Check) {
        throw '-SetLetterRegion cannot be combined with -Check'
    }
    Write-Step 'Setting the user region to en-US / United States'
    Set-Culture en-US
    if (Get-Command Set-WinHomeLocation -ErrorAction SilentlyContinue) {
        Set-WinHomeLocation -GeoId 244
    }
}

Write-Step 'Checking printing features'
Enable-PrintFeature 'Printing-PrintToPDFServices-Features'
Enable-PrintFeature 'Printing-XPSServices-Features'
Start-PrintSpooler

Write-Step 'Checking printer matrix'
Ensure-PrinterPort 'PORTPROMPT:'
Ensure-PrinterPort 'FILE:'
Ensure-PrinterDriver 'Microsoft Print To PDF'
Ensure-PrinterDriver 'Microsoft XPS Document Writer v4'
Ensure-PrinterDriver 'Microsoft PS Class Driver'
Ensure-Printer 'Microsoft Print to PDF' 'Microsoft Print To PDF' 'PORTPROMPT:' $false
Ensure-Printer 'Microsoft XPS Document Writer' 'Microsoft XPS Document Writer v4' 'PORTPROMPT:' $false
Ensure-Printer $PostScriptPrinterName 'Microsoft PS Class Driver' 'FILE:' $true

Write-Step 'Checking Ghostscript'
$ghostscript = Find-Ghostscript
if ($ghostscript -and -not (Test-PinnedGhostscript $ghostscript)) {
    $foundVersion = Get-GhostscriptVersion $ghostscript
    if ($Check) {
        throw "Ghostscript is version $foundVersion, expected pinned version $GhostscriptVersion"
    }
    Write-Step "Ghostscript $foundVersion is not the pinned version"
    $ghostscript = $null
}
if (-not $ghostscript) {
    if ($Check) {
        throw 'Ghostscript is missing'
    }
    Install-Ghostscript
    $ghostscript = Find-Ghostscript
}
if (-not $ghostscript) {
    throw 'Ghostscript was installed but gswin64c.exe could not be found'
}
if (-not (Test-PinnedGhostscript $ghostscript)) {
    $foundVersion = Get-GhostscriptVersion $ghostscript
    throw "Ghostscript is version $foundVersion, expected pinned version $GhostscriptVersion"
}
Test-Ghostscript $ghostscript

$region = Test-LetterRegion
if ($RequireLetterRegion -and -not $region.IsLetterDefault) {
    throw "A Letter-default region is required; current culture is $($region.Culture), GeoId $($region.GeoId). Pass -SetLetterRegion on a dedicated proof machine."
}

$printers = foreach ($name in @('Microsoft Print to PDF', 'Microsoft XPS Document Writer', $PostScriptPrinterName)) {
    Get-Printer -Name $name | Select-Object Name, DriverName, PortName, PrinterStatus
}

Write-Step 'Printer matrix ready'
[ordered]@{
    schema_version = 1
    printers = @($printers)
    ghostscript = $ghostscript
    letter_region = [ordered]@{
        required = [bool]$RequireLetterRegion
        culture = $region.Culture
        geo_id = $region.GeoId
        is_letter_default = $region.IsLetterDefault
    }
} | ConvertTo-Json -Depth 6 -Compress
