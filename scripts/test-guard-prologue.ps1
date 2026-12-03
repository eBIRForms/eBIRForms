# Dot-sourced (never run directly) by the Windows test recipes after their own pins: the pwsh
# mirror of scripts/dotenv-skip-guard.sh, reading the SAME scripts/test-guard-names.txt so the
# two platforms can never diverge (#751). Removes every listed name dotenv-load exported from
# the repository .env, re-applies the four pins, and builds $env:BIR_DOTENV_SKIP (names only)
# so the app's own .env read can neither put a removed key back nor replace a pin.
$keep = if ($env:BIR_GUARD_KEEP) { " $($env:BIR_GUARD_KEEP) " } else { ' ' }
$names = @()
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'test-guard-names.txt')) {
    $line = $line.Trim()
    if (-not $line -or $line.StartsWith('#')) { continue }
    foreach ($name in ($line -split '\s+')) {
        $names += $name
        if ($keep -notlike "* $name *") {
            Remove-Item "Env:$name" -ErrorAction SilentlyContinue
        }
    }
}
foreach ($pin in @('EBIR_TEST_ENV', 'BIR_AUTH_BYPASS', 'BIR_SFTP_DRY_RUN', 'BUWIZ_NO_KEYCHAIN')) {
    if ($keep -notlike "* $pin *") { Set-Item "Env:$pin" '1' }
}
$dotenvSkip = if ($env:BIR_DOTENV_SKIP) { $env:BIR_DOTENV_SKIP -replace '\s', ',' } else { '' }
foreach ($name in $names) {
    if (",$dotenvSkip," -notlike "*,$name,*") {
        $dotenvSkip = if ($dotenvSkip) { "$dotenvSkip,$name" } else { $name }
    }
}
$env:BIR_DOTENV_SKIP = $dotenvSkip
Remove-Item Env:BIR_GUARD_KEEP -ErrorAction SilentlyContinue
