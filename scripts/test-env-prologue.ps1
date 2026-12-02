# Dot-sourced (never run directly) by the Windows TEST recipes before anything else: the pwsh mirror
# of scripts/test-env-prologue.sh, reading the SAME scripts/test-env-passthrough.txt. Removes every
# variable not on the pass-through list, so a developer's .env (loaded into every recipe by just's
# `set dotenv-load`) cannot reach the test processes, then sets the four safety pins and a fresh
# temporary home and data folder — LOCALAPPDATA, APPDATA, USERPROFILE and HOME all point at it (#751).
$realHome = $env:USERPROFILE
if (-not $realHome) { $realHome = $env:HOME }
$pass = @()
$prefixes = @()
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'test-env-passthrough.txt')) {
    $line = $line.Trim()
    if (-not $line -or $line.StartsWith('#')) { continue }
    $name = ($line -split '\s+')[0]
    if ($name.EndsWith('*')) { $prefixes += $name.TrimEnd('*') } else { $pass += $name }
}
foreach ($var in (Get-ChildItem Env:).Name) {
    if ($pass -contains $var) { continue }
    $drop = $true
    foreach ($prefix in $prefixes) {
        if ($var.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { $drop = $false }
    }
    if ($pass -contains 'SystemRoot' -and $var -ieq 'SystemRoot') { $drop = $false }
    if ($drop) { Remove-Item "Env:$var" -ErrorAction SilentlyContinue }
}
$tempRoot = $env:TEMP
if (-not $tempRoot) { $tempRoot = [System.IO.Path]::GetTempPath() }
$tmp = New-Item -ItemType Directory -Path (Join-Path $tempRoot ("birtest-" + [guid]::NewGuid().ToString('N'))) -Force
$env:HOME = $tmp.FullName
$env:USERPROFILE = $tmp.FullName
$env:LOCALAPPDATA = Join-Path $tmp.FullName 'AppData\Local'
$env:APPDATA = Join-Path $tmp.FullName 'AppData\Roaming'
$env:XDG_DATA_HOME = Join-Path $tmp.FullName '.local\share'
$env:BIR_TEST_REAL_HOME = $realHome
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $realHome '.cargo' }
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = Join-Path $realHome '.rustup' }
$env:EBIR_TEST_ENV = '1'; $env:BIR_AUTH_BYPASS = '1'; $env:BIR_SFTP_DRY_RUN = '1'; $env:BUWIZ_NO_KEYCHAIN = '1'
# The same skip list the unix prologue builds: a spawned child's own load_dotenv skips every guarded name.
$skipNames = @()
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'test-guard-names.txt')) {
    $line = $line.Trim()
    if (-not $line -or $line.StartsWith('#')) { continue }
    foreach ($word in ($line -split '\s+')) { if ($word) { $skipNames += $word } }
}
$env:BIR_DOTENV_SKIP = ($skipNames -join ',')
