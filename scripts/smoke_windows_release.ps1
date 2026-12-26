# Installs and starts finished Windows files (Setup.exe, .msi, updater ZIP, .msix) as a person's computer would, and
# removes them again. A program passes when its window comes and still answers 10 seconds later. It does not look at
# the pages, at an update from an earlier version, or at another Windows than the one it runs on.
param(
    [Parameter(Mandatory)] [string[]] $Files,
    # Fails, instead of warning, where Windows cannot start an installed .msix (UAC is off).
    [switch] $RequireActivation
)

$ErrorActionPreference = 'Stop'
$programName = 'eBIRForms.exe'
$paths = @($Files | ForEach-Object { (Resolve-Path -Path $_).Path } | Sort-Object -Unique)
foreach ($path in $paths) {
    if ($path -notmatch '(-Setup\.exe|\.msi|\.zip|\.msix)$') { throw "Not a Windows release file: $path" }
}
if ($env:OS -ne 'Windows_NT') { throw 'The finished Windows files start only on Windows' }
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('ebirforms-start-' + [guid]::NewGuid().ToString('N'))

function Get-InstalledProgram {
    $roots = @($env:LOCALAPPDATA, $env:APPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)})
    # The temporary folder may be under LOCALAPPDATA: what this run unpacked is not installed.
    Get-ChildItem $roots -Filter $programName -File -Recurse -ErrorAction SilentlyContinue |
        Where-Object { -not $_.FullName.StartsWith($scratch, [StringComparison]::OrdinalIgnoreCase) }
}

function Get-OneInstalledProgram {
    $found = @(Get-InstalledProgram)
    if ($found.Count -ne 1) { throw "Expected one installed $programName, found $($found.Count)" }
    $found[0]
}

function Assert-NothingInstalled([string] $When) {
    if (@(Get-InstalledProgram).Count -ne 0) { throw "$programName is on this computer $When" }
}

# With a data folder of its own, and nothing that a run could send.
function Test-ProgramStart([string] $Name, [string] $Program) {
    $data = New-Item -ItemType Directory -Path (Join-Path $scratch ([guid]::NewGuid().ToString('N')))
    $start = [Diagnostics.ProcessStartInfo]::new($Program)
    $start.WorkingDirectory = Join-Path $env:WINDIR 'System32'
    $start.UseShellExecute = $false
    foreach ($key in @($start.Environment.Keys)) {
        if ($key -like 'BIR_SFTP_*') { [void]$start.Environment.Remove($key) }
    }
    $start.Environment['LOCALAPPDATA'] = $data.FullName
    $start.Environment['BIR_DATABASE_PATH'] = Join-Path $data.FullName 'start-test.db'
    foreach ($key in 'BIR_SFTP_DRY_RUN', 'BUWIZ_NO_KEYCHAIN', 'EBIR_TEST_ENV') { $start.Environment[$key] = '1' }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $until = (Get-Date).AddSeconds(60)
        while (-not $process.HasExited -and $process.MainWindowHandle -eq [IntPtr]::Zero -and (Get-Date) -lt $until) {
            Start-Sleep -Seconds 1
            $process.Refresh()
        }
        if ($process.HasExited) { throw "The program ended before it showed a window, exit code $($process.ExitCode)" }
        if ($process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'The program showed no window within 60 seconds' }
        Start-Sleep -Seconds 10
        $process.Refresh()
        if ($process.HasExited) { throw "The program ended within 10 seconds, exit code $($process.ExitCode)" }
        if (-not $process.Responding) { throw 'The window does not answer' }
        Write-Host "$($Name): started, window '$($process.MainWindowTitle)'"
    } finally {
        if (-not $process.HasExited) {
            $process.Kill()
            $process.WaitForExit()
        }
    }
}

function Test-Setup([string] $Path) {
    Assert-NothingInstalled 'before Setup.exe runs'
    $quiet = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
    $setup = Start-Process $Path -ArgumentList $quiet -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Setup.exe ended with exit code $($setup.ExitCode)" }
    $program = Get-OneInstalledProgram
    # The uninstaller is one level above the folder that an update replaces.
    $uninstaller = @(Get-ChildItem $program.Directory.Parent.FullName -Filter 'unins*.exe' -File)
    if ($uninstaller.Count -ne 1) { throw "Expected one uninstaller, found $($uninstaller.Count)" }
    try { Test-ProgramStart 'Setup.exe' $program.FullName } finally {
        $removal = Start-Process $uninstaller[0].FullName -ArgumentList $quiet -Wait -PassThru
    }
    if ($removal.ExitCode -ne 0) { throw "The uninstaller ended with exit code $($removal.ExitCode)" }
    Assert-NothingInstalled 'after its removal'
}

function Test-Msi([string] $Path) {
    Assert-NothingInstalled 'before the .msi is installed'
    $log = Join-Path $scratch 'msi.log'
    $install = Start-Process msiexec.exe -Wait -PassThru -ArgumentList @('/i', "`"$Path`"", '/qn', '/norestart', '/l*v', "`"$log`"")
    if ($install.ExitCode -notin 0, 3010) {
        Get-Content -LiteralPath $log -Tail 60 | Write-Host
        throw "The .msi was not installed: exit code $($install.ExitCode)"
    }
    try { Test-ProgramStart '.msi' (Get-OneInstalledProgram).FullName } finally {
        $removal = Start-Process msiexec.exe -Wait -PassThru -ArgumentList @('/x', "`"$Path`"", '/qn', '/norestart')
    }
    if ($removal.ExitCode -notin 0, 3010) { throw "The .msi was not removed: exit code $($removal.ExitCode)" }
    Assert-NothingInstalled 'after its removal'
}

function Test-Zip([string] $Path) {
    $folder = Join-Path $scratch 'zip'
    Expand-Archive -LiteralPath $Path -DestinationPath $folder
    $programs = @(Get-ChildItem $folder -Filter $programName -File -Recurse)
    if ($programs.Count -ne 1) { throw "Expected one $programName in the ZIP, found $($programs.Count)" }
    Test-ProgramStart 'ZIP' $programs[0].FullName
}

function Test-Msix([string] $Path) {
    $smoke = @('-NoProfile', '-File', (Join-Path $PSScriptRoot 'smoke_msix.ps1'))
    if ($RequireActivation) { $smoke += '-RequireActivation' }
    $certificate = $null
    try {
        if ((Get-AuthenticodeSignature -LiteralPath $Path).Status -ne 'Valid') {
            # Windows installs only a signed package: sign a copy that ends with this run, never the file itself.
            # The copy holds the package's own files; only the publisher becomes the test certificate's name.
            $sdk = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\10.*\x64' -Directory |
                Sort-Object { [version](Split-Path $_.Parent.FullName -Leaf) } -Descending | Select-Object -First 1
            if (-not $sdk) { throw 'Windows SDK bin\10.*\x64 directory was not found' }
            $layout = Join-Path $scratch 'msix'
            & (Join-Path $sdk.FullName 'makeappx.exe') unpack /p $Path /d $layout /o | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "makeappx unpack failed: $LASTEXITCODE" }
            foreach ($made in 'AppxBlockMap.xml', '[Content_Types].xml', 'AppxSignature.p7x') {
                Remove-Item -LiteralPath (Join-Path $layout $made) -ErrorAction SilentlyContinue
            }
            $certificate = New-SelfSignedCertificate -Type CodeSigningCert `
                -Subject 'CN=eBIRForms NSH CI Test Signing' -CertStoreLocation 'Cert:\CurrentUser\My'
            $manifestPath = Join-Path $layout 'AppxManifest.xml'
            $manifest = [xml]::new()
            $manifest.PreserveWhitespace = $true
            $manifest.Load($manifestPath)
            $manifest.Package.Identity.SetAttribute('Publisher', $certificate.Subject)
            $manifest.Save($manifestPath)
            $copy = Join-Path $scratch 'copy.msix'
            & (Join-Path $sdk.FullName 'makeappx.exe') pack /d $layout /p $copy /o | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed: $LASTEXITCODE" }
            & (Join-Path $sdk.FullName 'signtool.exe') sign /fd SHA256 /sha1 $certificate.Thumbprint $copy
            if ($LASTEXITCODE -ne 0) { throw "signtool failed: $LASTEXITCODE" }
            $public = Join-Path $scratch 'copy.cer'
            Export-Certificate -Cert $certificate -FilePath $public | Out-Null
            $smoke += @('-Package', $copy, '-Certificate', $public)
        } else {
            $smoke += @('-Package', $Path)
        }
        & powershell.exe @smoke
        if ($LASTEXITCODE -ne 0) { throw "smoke_msix.ps1 failed: $LASTEXITCODE" }
    } finally {
        if ($certificate) { Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -DeleteKey }
    }
}

# Every file is tried, so one run names all that fail.
$PSNativeCommandUseErrorActionPreference = $false
$failed = [Collections.Generic.List[string]]::new()
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    foreach ($path in $paths) {
        $name = Split-Path $path -Leaf
        Write-Host "== $name"
        try {
            switch -Regex ($name) {
                '-Setup\.exe$' { Test-Setup $path }
                '\.msi$' { Test-Msi $path }
                '\.zip$' { Test-Zip $path }
                '\.msix$' { Test-Msix $path }
            }
            Write-Host "$($name): passed"
        } catch {
            $failed.Add($name)
            Write-Host "::error title=$name does not start::$($_.Exception.Message)"
        }
    }
} finally {
    Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed.Count -ne 0) { throw "Not every Windows file installs and starts: $($failed -join ', ')" }
